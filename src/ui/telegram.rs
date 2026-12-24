//! The requests of the page about the owner's bot (docs/DESIGN.md §10.5).
//! Every change carries the page's token; no answer holds the key or the
//! account's number.

use super::*;
use crate::telegram::{self as bot, Api};

/// What the page reaches Telegram with and starts the listener by.
pub(super) struct Phone {
    pub api: fn(String) -> Box<dyn Api + Send>,
    pub start: fn(&Path, &str),
}

pub(super) const PHONE: Phone = Phone {
    api: bot::curl,
    start: bot::start_if_connected,
};

fn refused(word: &str) -> Problem {
    Problem(400, word.to_string())
}

impl Server {
    /// `GET /api/telegram`.
    pub(super) fn telegram(&self) -> Answer {
        Ok(bot::view(&self.dir, time::now_secs()))
    }

    /// The listener, if there is something to listen for, and what the page
    /// shows now.
    fn telegram_changed(&self) -> Answer {
        (self.phone.start)(&self.dir, &self.space);
        self.telegram()
    }

    fn telegram_api(&self) -> Option<Box<dyn Api + Send>> {
        bot::key(&self.dir).map(self.phone.api)
    }

    /// `POST /api/telegram/connect`: `key`.
    pub(super) fn telegram_connect(&self, request: &Request) -> Answer {
        let body = self.changing(request)?;
        let key = body.str_at("key").unwrap_or("").trim();
        let mut api = (self.phone.api)(key.to_string());
        bot::connect(&self.dir, time::now_secs(), key, api.as_mut())
            .map_err(|trouble| refused(trouble.word()))?;
        self.telegram_changed()
    }

    /// `POST /api/telegram/code`.
    pub(super) fn telegram_code(&self, request: &Request) -> Answer {
        self.changing(request)?;
        if !bot::new_code(&self.dir, time::now_secs())? && bot::key(&self.dir).is_none() {
            return Err(refused("off"));
        }
        self.telegram_changed()
    }

    /// `POST /api/telegram/confirm`: `yes`.
    pub(super) fn telegram_confirm(&self, request: &Request) -> Answer {
        let body = self.changing(request)?;
        // Nothing but a plain yes connects anybody.
        let Some(Value::Bool(yes)) = body.get("yes") else {
            return Err(refused("yes is true or false"));
        };
        if let Some(mut api) = self.telegram_api() {
            // Too late or nobody waiting, the answer shows as much.
            bot::confirm(
                &self.dir,
                time::now_secs(),
                *yes,
                &bot::machine_name(),
                api.as_mut(),
            )?;
        }
        self.telegram_changed()
    }

    /// `POST /api/telegram/notify`: `on`.
    pub(super) fn telegram_notify(&self, request: &Request) -> Answer {
        let body = self.changing(request)?;
        let Some(Value::Bool(on)) = body.get("on") else {
            return Err(refused("on is true or false"));
        };
        if !bot::notify(&self.dir, *on)? {
            return Err(refused("off"));
        }
        self.telegram_changed()
    }

    /// `POST /api/telegram/test`.
    pub(super) fn telegram_test(&self, request: &Request) -> Answer {
        self.changing(request)?;
        let mut api = self.telegram_api().ok_or_else(|| refused("off"))?;
        bot::test(&self.dir, &bot::machine_name(), api.as_mut())
            .ok_or_else(|| refused("off"))?
            .map_err(|trouble| refused(trouble.word()))?;
        self.telegram_changed()
    }

    /// `POST /api/telegram/disconnect`.
    pub(super) fn telegram_disconnect(&self, request: &Request) -> Answer {
        self.changing(request)?;
        let mut api = self.telegram_api();
        bot::disconnect(&self.dir, api.as_deref_mut().map(|api| api as &mut dyn Api))?;
        self.telegram()
    }
}

/// The tests' own: no network and no process.
#[cfg(test)]
pub(super) fn stand_in() -> Phone {
    Phone {
        api: crate::telegram::tests::page_api,
        start: |_, _| {},
    }
}
