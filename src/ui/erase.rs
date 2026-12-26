//! Erasing a record from the page (docs/DESIGN.md §4.1, "Erasing"): what
//! would go, and the erasure itself once the person typed the title.

use super::store::bad;
use super::*;
use crate::erase::{self, Found, Plan};

fn list(found: &[Found]) -> Value {
    let one = |f: &Found| {
        obj(vec![
            ("id", Value::Str(record::id_hex(f.record.id))),
            ("kind", s(&f.record.kind)),
            ("title", s(&f.record.title)),
            ("project", s(&f.record.project)),
            ("versions", Value::Num(f.versions as f64)),
        ])
    };
    Value::Arr(found.iter().map(one).collect())
}

fn shown(plan: &Plan) -> Value {
    obj(vec![
        ("records", list(&plan.records)),
        ("beside", list(&plan.beside)),
        ("session", list(&plan.session)),
        ("events", Value::Num(plan.events.len() as f64)),
        (
            "files",
            Value::Arr(plan.files.iter().map(|f| s(f)).collect()),
        ),
        ("out_of_reach", s(erase::OUT_OF_REACH)),
        ("seen", s(&plan.seen)),
    ])
}

impl Server {
    /// `POST /api/records/erase-plan`: `id` (the full id), and if wanted
    /// `phrase` and `keep` (a list of full ids). Changes nothing; it is sent
    /// with POST because a phrase may be a password.
    ///
    /// `POST /api/records/erase`: the same with `seen` from that answer and
    /// `title`, typed by the person.
    pub(super) fn record_erase(&self, request: &Request, for_good: bool) -> Answer {
        let body = self.changing(request)?;
        let id = |text: &str| {
            record::parse_id(text).ok_or_else(|| bad("which record? give its full id"))
        };
        let keep = body.get("keep").and_then(Value::as_array);
        let wanted = erase::Request {
            id: id(body.str_at("id").unwrap_or(""))?,
            phrase: body.str_at("phrase").unwrap_or("").to_string(),
            keep: keep
                .into_iter()
                .flatten()
                .map(|v| id(v.as_str().unwrap_or("")))
                .collect::<Result<_, _>>()?,
        };
        let refused = |why| Problem(409, why);
        if !for_good {
            return Ok(shown(&erase::plan(&self.dir, &wanted).map_err(refused)?));
        }
        let head = self
            .index()?
            .by_prefix(&record::id_hex(wanted.id))?
            .ok_or_else(|| Problem(404, "no such record".into()))?;
        let typed = body.str_at("title").unwrap_or("").trim();
        if typed.is_empty() || typed != head.title.trim() {
            return Err(bad("the title typed is not the title of this record"));
        }
        let _one = self.changing.lock().unwrap_or_else(|e| e.into_inner());
        let seen = body.str_at("seen").unwrap_or("");
        let done = erase::run(&self.dir, &wanted, seen).map_err(refused)?;
        crate::sync::start_detached(&self.dir, &self.space);
        Ok(shown(&done))
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{KEY, TOKEN, record as version, server};
    use super::*;

    #[test]
    fn the_page_erases_a_record_only_with_its_title_typed() {
        let id = 0xaaaa_0000_0000_0000_0000_0000_0000_0001u128;
        let title = "staging port is 6432";
        let server = server(vec![version(id, 100, "config", "github.com/a/b", title)]);
        let ask = |path: &str, more: &str| {
            let id = record::id_hex(id);
            let body = format!("{{\"token\":\"{TOKEN}\",\"id\":\"{id}\"{more}}}");
            let head = format!(
                "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:4780\r\nCookie: {COOKIE}={KEY}\r\nContent-Length: {}\r\n\r\n",
                body.len()
            );
            let mut request = parse_head(&head).unwrap();
            request.body = body;
            let answer = server.answer(&request);
            let text = String::from_utf8(answer.body).unwrap();
            (answer.status, json::parse(&text).unwrap_or(Value::Null))
        };
        let (status, plan) = ask("/api/records/erase-plan", "");
        assert_eq!(status, 200);
        let seen = plan.str_at("seen").unwrap().to_string();
        let records = plan.get("records").and_then(Value::as_array).unwrap();
        assert_eq!(records[0].str_at("title"), Some(title));

        let erase = "/api/records/erase";
        let with = |title: &str, seen: &str| format!(",\"title\":\"{title}\",\"seen\":\"{seen}\"");
        assert_eq!(ask(erase, &with("another title", &seen)).0, 400);
        assert_eq!(ask(erase, &with(title, "0")).0, 409);
        assert_eq!(
            crate::log::history(&server.dir, id).unwrap()[0].title,
            title
        );
        assert_eq!(ask(erase, &with(title, &seen)).0, 200);
        assert!(crate::log::history(&server.dir, id).unwrap()[0].is_mark());
    }
}
