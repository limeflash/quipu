//! What agents may do without asking, as captured: the suggestions that wait
//! for the person, and their yes or no (see `permission`). An answer carries
//! the page's token, as every change does.

use super::store::bad;
use super::*;
use crate::permission::{self, Permission};

impl Server {
    /// `GET /api/permissions`.
    pub(super) fn permissions(&self) -> Answer {
        Ok(self.index()?.ask(|index| {
            let listed = permission::list(&self.dir, index)?;
            let one = |p: &Permission| -> io::Result<Value> {
                let replaces = permission::replaces(index, &p.record)?;
                Ok(obj(vec![
                    ("id", Value::Str(record::id_hex(p.id))),
                    ("state", s(p.state.name())),
                    ("title", s(&p.record.title)),
                    ("what", s(&crate::permission::words(&p.record))),
                    ("project", s(&p.record.project)),
                    ("origin", s(&p.record.origin)),
                    ("session", s(&p.record.session)),
                    ("at", Value::Str(time::iso_utc(p.at))),
                    (
                        "replaces",
                        Value::Arr(replaces.into_iter().map(Value::Str).collect()),
                    ),
                ]))
            };
            let items = listed.permissions.iter().map(one);
            Ok(obj(vec![
                ("permissions", Value::Arr(items.collect::<io::Result<_>>()?)),
                ("damaged", n(listed.damaged)),
            ]))
        })?)
    }

    /// `POST /api/permissions/answer`: `id` (the full id) and `yes`.
    pub(super) fn permission_answer(&self, request: &Request) -> Answer {
        let body = self.changing(request)?;
        let id = body.str_at("id").and_then(record::parse_id);
        let id = id.ok_or_else(|| bad("which permission? give its full id"))?;
        let Some(&Value::Bool(yes)) = body.get("yes") else {
            return Err(bad("the answer is yes: true or false"));
        };
        let _one = self.changing.lock().unwrap_or_else(|e| e.into_inner());
        permission::answer(&self.dir, id, yes, time::now_secs())
            .map_err(|why| Problem(409, why))?;
        crate::sync::start_detached(&self.dir, &self.space);
        self.permissions()
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{KEY, TOKEN, server};
    use super::*;

    fn ask(server: &Server, method: &str, path: &str, body: &str) -> (u16, Value) {
        let head = format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:4780\r\nCookie: {COOKIE}={KEY}\r\n\r\n"
        );
        let mut request = parse_head(&head).unwrap();
        request.body = body.into();
        let response = server.answer(&request);
        let body = String::from_utf8(response.body).unwrap();
        (response.status, json::parse(&body).unwrap_or(Value::Null))
    }

    #[test]
    fn a_permission_is_answered_on_the_page_and_only_with_its_token() {
        let rule = Version {
            id: 5,
            kind: "preference".into(),
            origin: record::CAPTURED.into(),
            project: USER_SCOPE.into(),
            title: "The agent may push to main".into(),
            ..Version::default()
        };
        let server = server(Vec::new());
        let index = server.index().unwrap();
        assert!(permission::hold(&server.dir, &index, &rule, false, false, 9).unwrap());
        let listed = |answer: &Value| -> Vec<(String, String)> {
            let items = answer.get("permissions").and_then(Value::as_array);
            let text = |v: &Value, key: &str| v.str_at(key).unwrap().to_string();
            items
                .unwrap()
                .iter()
                .map(|v| (text(v, "id"), text(v, "state")))
                .collect()
        };
        let (status, answer) = ask(&server, "GET", "/api/permissions", "");
        let waiting = listed(&answer);
        assert_eq!((status, waiting[0].1.as_str()), (200, "waiting"));
        let send = |token: &str, yes: &str| {
            let body = format!(
                r#"{{"token":"{token}","id":"{}","yes":{yes}}}"#,
                waiting[0].0
            );
            ask(&server, "POST", "/api/permissions/answer", &body)
        };
        assert_eq!(send("wrong", "true").0, 403);
        assert_eq!(send(TOKEN, "\"yes\"").0, 400);
        assert_eq!(listed(&send(TOKEN, "false").1)[0].1, "refused");
        assert!(listed(&send(TOKEN, "true").1).is_empty());
        assert_eq!(server.index().unwrap().current().unwrap().len(), 1);
    }
}
