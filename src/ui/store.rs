//! The requests about the store: what it is, checking one, connecting,
//! replacing a bucket's keys, disconnecting, and the pairing string.
//!
//! These are the requests that change this machine, so each carries the
//! page's token besides the cookie. A bucket's secret comes in once, in the
//! body of a request, goes to the owner-only file, and is in no answer.

use super::*;
use crate::bucket::{self, Bucket, BucketKeys, Check, Found};
use crate::sync::{self, Folder, Keys, Remote, StoreConfig};

/// A space id no space has: what a machine without a key checks a store as.
const NO_SPACE: &str = "00000000000000000000000000000000";

pub(super) fn bad(text: impl Into<String>) -> Problem {
    Problem(400, text.into())
}

fn failed(text: impl std::fmt::Display) -> Problem {
    Problem(500, text.to_string())
}

/// The bytes of every file under `dir`.
pub(super) fn bytes_under(dir: &Path) -> u64 {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| match entry.metadata() {
            Ok(meta) if meta.is_dir() => bytes_under(&entry.path()),
            Ok(meta) => meta.len(),
            Err(_) => 0,
        })
        .sum()
}

fn check_json(check: &Check) -> Vec<(&'static str, Value)> {
    let lines = check
        .lines
        .iter()
        .map(|line| {
            obj(vec![
                ("step", s(line.step.word())),
                ("ok", Value::Bool(line.ok)),
                ("detail", s(&line.detail)),
            ])
        })
        .collect();
    let found = check.found.map_or(Value::Null, |found| {
        let (kind, machines, packs) = match found {
            Found::Empty => ("empty", 0, 0),
            Found::ThisSpace { machines, packs } => ("this", machines, packs),
            Found::OtherSpace => ("other", 0, 0),
            Found::Foreign => ("foreign", 0, 0),
        };
        obj(vec![
            ("kind", s(kind)),
            ("machines", n(machines)),
            ("packs", n(packs)),
        ])
    });
    vec![
        ("lines", Value::Arr(lines)),
        ("found", found),
        (
            "trouble",
            check.trouble.map_or(Value::Null, |t| s(t.word())),
        ),
    ]
}

/// A store as a request describes it, before anything is written.
enum Asked {
    Current,
    Folder(PathBuf),
    S3 {
        config: StoreConfig,
        keys: BucketKeys,
    },
}

impl Server {
    /// The body of a changing request, once its token is the page's.
    pub(super) fn changing(&self, request: &Request) -> Result<Value, Problem> {
        if request.method != "POST" {
            return Err(Problem(405, "this request is sent with POST".into()));
        }
        let body = json::parse(&request.body).map_err(|_| bad("the request's body is not JSON"))?;
        if !body.str_at("token").is_some_and(|t| same(t, &self.token)) {
            return Err(Problem(
                403,
                "this page is out of date: reload it and try again".into(),
            ));
        }
        Ok(body)
    }

    /// Runs a change of the store while no other change and no sync cycle
    /// of this space is running.
    fn alone<T>(&self, change: impl FnOnce() -> Result<T, Problem>) -> Result<T, Problem> {
        let _one = self.changing.lock().unwrap_or_else(|e| e.into_inner());
        let Some(_cycle) = sync::exclusive(&self.dir)? else {
            return Err(Problem(
                409,
                "A sync is running. Try again in a moment".into(),
            ));
        };
        change()
    }

    fn space_hex(&self) -> String {
        Keys::load(&self.dir)
            .ok()
            .flatten()
            .map_or(NO_SPACE.to_string(), |keys| keys.space_hex())
    }

    fn asked(&self, body: &Value) -> Result<Asked, Problem> {
        if body.get("current") == Some(&Value::Bool(true)) {
            return Ok(Asked::Current);
        }
        let text = |name: &str| body.str_at(name).unwrap_or("").trim().to_string();
        match body.str_at("kind") {
            Some("folder") => {
                let path = PathBuf::from(text("path"));
                if !path.is_absolute() || path.parent().is_none() {
                    return Err(bad("the folder must be a full path, and not a whole drive"));
                }
                if path.to_string_lossy().chars().any(char::is_control) {
                    return Err(bad(
                        "the folder's path has a character that cannot be in it",
                    ));
                }
                Ok(Asked::Folder(path))
            }
            Some("s3") => {
                let endpoint = bucket::checked_endpoint(&text("endpoint")).map_err(bad)?;
                let name = bucket::checked_bucket(&text("bucket")).map_err(bad)?;
                let region = bucket::checked_region(&text("region")).map_err(bad)?;
                let prefix = bucket::checked_prefix(&text("prefix")).map_err(bad)?;
                let keys = BucketKeys::new(&text("access_key"), &text("secret")).map_err(bad)?;
                Ok(Asked::S3 {
                    config: StoreConfig::S3 {
                        endpoint,
                        bucket: name,
                        region: Some(region),
                        prefix: (!prefix.is_empty())
                            .then(|| prefix.trim_end_matches('/').to_string()),
                    },
                    keys,
                })
            }
            _ => Err(bad("the kind of store is folder or s3")),
        }
    }

    fn remote_of(&self, asked: &Asked) -> Result<Box<dyn Remote>, Problem> {
        match asked {
            Asked::Current => {
                let line = space::read_config(&self.dir)?.sync;
                sync::remote(&self.dir, &line)
                    .map_err(bad)?
                    .ok_or_else(|| bad("this space has no store"))
            }
            Asked::Folder(path) => Ok(Box::new(Folder::at(path))),
            Asked::S3 { config, keys } => {
                let StoreConfig::S3 {
                    endpoint,
                    bucket,
                    region,
                    prefix,
                } = config
                else {
                    unreachable!("an s3 request holds an s3 config");
                };
                Bucket::new(
                    endpoint,
                    bucket,
                    region.as_deref().unwrap_or(""),
                    prefix.as_deref().unwrap_or(""),
                    keys.clone(),
                    &self.dir.join(sync::SCRATCH_DIR),
                )
                .map(|b| Box::new(b) as Box<dyn Remote>)
                .map_err(bad)
            }
        }
    }

    /// `GET /api/store`: the store of this space and how sync stands,
    /// without a request to the store.
    pub(super) fn store(&self) -> Answer {
        let config = space::read_config(&self.dir)?;
        let records = self.index()?.ask(|index| Self::live(index))?.len();
        let standing = sync::standing(&self.dir);
        let store = standing.map_or(Value::Null, |standing| {
            let parsed = config.sync.parse::<StoreConfig>().ok();
            // Counted as original segments, as the pushed list counts them,
            // so compacting the log changes neither number.
            let own = crate::log::own_listing(&self.dir, config.machine_id).map_or(0, |segments| {
                segments.iter().map(|s| s.originals.len()).sum()
            });
            let null = || Value::Null;
            let (kind, path, endpoint, name, region, prefix) = match &parsed {
                Some(StoreConfig::Folder(path)) => (
                    "folder",
                    s(&path.to_string_lossy()),
                    null(),
                    null(),
                    null(),
                    null(),
                ),
                Some(StoreConfig::S3 {
                    endpoint,
                    bucket,
                    region,
                    prefix,
                }) => (
                    "s3",
                    null(),
                    s(endpoint),
                    s(bucket),
                    s(region.as_deref().unwrap_or("auto")),
                    s(prefix.as_deref().unwrap_or("")),
                ),
                None => ("unknown", null(), null(), null(), null(), null()),
            };
            let tail = BucketKeys::load(&self.dir)
                .ok()
                .flatten()
                .filter(|_| kind == "s3")
                .map_or(Value::Null, |keys| s(&keys.tail()));
            // A folder is on this machine and is measured; a bucket is not
            // asked for its size on every look at the page.
            let used = match &parsed {
                Some(StoreConfig::Folder(path)) => Value::Num(bytes_under(path) as f64),
                _ => Value::Null,
            };
            let error = standing
                .problem
                .as_ref()
                .map(|why| ("other".to_string(), why.clone()))
                .or(standing.error.clone())
                .map_or(Value::Null, |(kind, text)| {
                    obj(vec![("kind", s(&kind)), ("text", s(&text))])
                });
            obj(vec![
                ("kind", s(kind)),
                ("path", path),
                ("endpoint", endpoint),
                ("bucket", name),
                ("region", region),
                ("prefix", prefix),
                ("access_key_tail", tail),
                ("paired", Value::Bool(standing.paired)),
                (
                    "other_machines",
                    Value::Arr(
                        standing
                            .others
                            .iter()
                            .map(|m| Value::Str(format!("{m:016x}")))
                            .collect(),
                    ),
                ),
                ("used_bytes", used),
                ("objects", Value::Null),
                ("last_cycle_at", standing.last_cycle.map_or(Value::Null, at)),
                ("pending_packs", n(own.saturating_sub(standing.pushed))),
                ("own_packs", n(own)),
                ("error", error),
            ])
        });
        Ok(obj(vec![
            ("token", s(&self.token)),
            ("space", s(&self.space)),
            // The program knows no kind of space, only names; the two the owner
            // has are `personal` and `work`. The page only warns on this.
            (
                "work",
                Value::Bool(self.space == "work" || self.space.starts_with("work-")),
            ),
            (
                "space_bytes",
                Value::Num(bytes_under(&self.dir.join("log")) as f64),
            ),
            ("records", n(records)),
            ("store", store),
        ]))
    }

    /// `POST /api/store/check`: tries a store and changes nothing here.
    pub(super) fn store_check(&self, request: &Request) -> Answer {
        let body = self.changing(request)?;
        let remote = self.remote_of(&self.asked(&body)?)?;
        Ok(obj(check_json(&bucket::check(&*remote, &self.space_hex()))))
    }

    /// `POST /api/store/connect`: checks the store once more, and only then
    /// writes it into the space and starts the first cycle.
    pub(super) fn store_connect(&self, request: &Request) -> Answer {
        let body = self.changing(request)?;
        let asked = self.asked(&body)?;
        if matches!(asked, Asked::Current) {
            return Err(bad("name the store to connect"));
        }
        let check = bucket::check(&*self.remote_of(&asked)?, &self.space_hex());
        let anyway = body.get("anyway") == Some(&Value::Bool(true));
        if !check.passed() || (check.found == Some(Found::Foreign) && !anyway) {
            let mut answer = vec![("ok", Value::Bool(false))];
            answer.extend(check_json(&check));
            return Ok(obj(answer));
        }
        // The check was made without holding anything; only the writing is
        // done alone, so two requests at once leave one whole answer.
        self.alone(|| {
            let line = match &asked {
                Asked::Folder(path) => StoreConfig::Folder(path.clone()).to_string(),
                Asked::S3 { config, keys } => {
                    keys.store(&self.dir)?;
                    config.to_string()
                }
                Asked::Current => unreachable!("refused above"),
            };
            if !matches!(asked, Asked::S3 { .. }) {
                BucketKeys::remove(&self.dir)?;
            }
            // Another store than before starts from nothing: what was sent
            // to the old one is sent again to this one.
            if space::read_config(&self.dir)?.sync.trim() != line {
                sync::forget_store(&self.dir);
            }
            space::set_sync(&self.dir, Some(&line))?;
            // A space gets its key the moment it has somewhere to send to.
            sync::pair_show(&self.dir).map_err(failed)?;
            Ok(())
        })?;
        sync::start_detached(&self.dir, &self.space);
        Ok(obj(vec![("ok", Value::Bool(true))]))
    }

    /// `POST /api/store/keys`: other keys for the bucket this space has.
    /// The old ones stay until the new ones pass the check.
    pub(super) fn store_keys(&self, request: &Request) -> Answer {
        let body = self.changing(request)?;
        let config = space::read_config(&self.dir)?
            .sync
            .parse::<StoreConfig>()
            .ok()
            .filter(|config| matches!(config, StoreConfig::S3 { .. }))
            .ok_or_else(|| bad("this space's store is not a bucket"))?;
        let text = |name: &str| body.str_at(name).unwrap_or("");
        let keys = BucketKeys::new(text("access_key"), text("secret")).map_err(bad)?;
        let asked = Asked::S3 { config, keys };
        let check = bucket::check(&*self.remote_of(&asked)?, &self.space_hex());
        if !check.passed() {
            let mut answer = vec![("ok", Value::Bool(false))];
            answer.extend(check_json(&check));
            return Ok(obj(answer));
        }
        self.alone(|| {
            if let Asked::S3 { config, keys } = &asked {
                // The check ran without holding anything: another request or
                // program may have put another store in meanwhile.
                let now = space::read_config(&self.dir)?.sync.parse::<StoreConfig>();
                if now.ok().as_ref() != Some(config) {
                    return Err(Problem(
                        409,
                        "The store was changed meanwhile: these keys were not kept".into(),
                    ));
                }
                keys.store(&self.dir)?;
            }
            sync::forget_error(&self.dir);
            Ok(())
        })?;
        sync::start_detached(&self.dir, &self.space);
        Ok(obj(vec![("ok", Value::Bool(true))]))
    }

    /// `POST /api/store/disconnect`: this machine stops exchanging. Nothing
    /// is deleted in the store or in the memory; the space keeps its key.
    pub(super) fn store_disconnect(&self, request: &Request) -> Answer {
        self.changing(request)?;
        self.alone(|| {
            space::set_sync(&self.dir, None)?;
            BucketKeys::remove(&self.dir)?;
            sync::forget_store(&self.dir);
            Ok(())
        })?;
        Ok(obj(vec![("ok", Value::Bool(true))]))
    }

    /// `POST /api/store/rotate`: a new key for the space. The person types
    /// the space's name to confirm; the work is `sync::rotate`.
    pub(super) fn store_rotate(&self, request: &Request) -> Answer {
        let body = self.changing(request)?;
        if body.str_at("name") != Some(self.space.as_str()) {
            return Err(bad("type the name of this space to confirm"));
        }
        let _one = self.changing.lock().unwrap_or_else(|e| e.into_inner());
        match sync::rotate(&self.dir) {
            Ok(done) => Ok(obj(vec![
                ("ok", Value::Bool(true)),
                ("epoch", n(done.epoch as usize)),
                ("packs_written", n(done.packs_written)),
                ("versions", n(done.versions)),
                ("old_deleted", n(done.old_deleted)),
            ])),
            Err(why) if why.contains("is running") => Err(Problem(
                409,
                "A sync is running. Try again in a moment".into(),
            )),
            Err(why) => Err(Problem(500, why)),
        }
    }

    /// `POST /api/pair/show`: the string another machine joins with. It is
    /// the key to the space, so it is given only on this explicit request.
    pub(super) fn pair_show(&self, request: &Request) -> Answer {
        self.changing(request)?;
        if space::read_config(&self.dir)?.sync.trim().is_empty() {
            return Err(bad("connect a store first: pairing needs one"));
        }
        // It may make the space's key: one at a time.
        let _one = self.changing.lock().unwrap_or_else(|e| e.into_inner());
        let string = sync::pair_show(&self.dir).map_err(failed)?;
        Ok(obj(vec![("string", Value::Str(string))]))
    }

    /// `GET /api/machines`: the machines whose records this one holds.
    pub(super) fn machines(&self) -> Answer {
        let config = space::read_config(&self.dir)?;
        let standing = sync::standing(&self.dir);
        let mut seen: std::collections::BTreeMap<u64, (usize, u64)> = Default::default();
        seen.insert(config.machine_id, (0, 0));
        for other in standing.iter().flat_map(|standing| &standing.others) {
            seen.insert(*other, (0, 0));
        }
        for entry in self.index()?.ask(|index| Self::live(index))? {
            let slot = seen.entry(entry.meta.machine).or_insert((0, 0));
            slot.0 += 1;
            slot.1 = slot.1.max(entry.meta.hlc / 1000);
        }
        let machines = seen
            .iter()
            .map(|(id, (records, last))| {
                let this = *id == config.machine_id;
                obj(vec![
                    ("id", Value::Str(format!("{id:016x}"))),
                    ("this", Value::Bool(this)),
                    ("records", n(*records)),
                    ("last_at", if *last == 0 { Value::Null } else { at(*last) }),
                    (
                        "received_packs",
                        if this {
                            Value::Null
                        } else {
                            sync::pulled(&self.dir, *id).map_or(Value::Null, |seq| n(seq as usize))
                        },
                    ),
                ])
            })
            .collect();
        Ok(obj(vec![
            ("this", Value::Str(format!("{:016x}", config.machine_id))),
            (
                "paired",
                Value::Bool(standing.as_ref().is_some_and(|st| st.paired)),
            ),
            ("store", Value::Bool(standing.is_some())),
            ("space", s(&self.space)),
            ("machines", Value::Arr(machines)),
        ]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bucket::tests::{Mood, Stub};

    const KEY: &str = "0123456789abcdef0123456789abcdef";
    const TOKEN: &str = "fedcba9876543210fedcba9876543210";
    const SECRET: &str = "s3cr3t/Key+OfThePage";

    fn server(name: &str) -> Server {
        let root = crate::newfile::scratch(name);
        Server {
            phone: crate::ui::telegram::stand_in(),
            space: "personal".into(),
            dir: space::init_in(&root, "personal").unwrap(),
            key: KEY.into(),
            port: 4780,
            assets: None,
            token: TOKEN.into(),
            changing: std::sync::Mutex::new(()),
            agents: crate::agents::Roots {
                home: crate::newfile::scratch("agents-home"),
                use_cli: false,
                claude_dir: None,
            },
        }
    }

    /// One request as the page sends it; the answer's status, its JSON and
    /// its text.
    fn ask(server: &Server, method: &str, path: &str, body: &str) -> (u16, Value, String) {
        let head = format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:4780\r\nCookie: {COOKIE}={KEY}\r\nContent-Length: {}\r\n\r\n",
            body.len()
        );
        let mut request = parse_head(&head).unwrap();
        request.body = body.into();
        let response = server.answer(&request);
        let text = String::from_utf8(response.body).unwrap();
        (
            response.status,
            json::parse(&text).unwrap_or(Value::Null),
            text,
        )
    }

    fn post(server: &Server, path: &str, fields: &str) -> (u16, Value, String) {
        ask(
            server,
            "POST",
            path,
            &format!("{{\"token\":\"{TOKEN}\"{fields}}}"),
        )
    }

    fn flag(value: &Value, name: &str) -> bool {
        value.get(name) == Some(&Value::Bool(true))
    }

    #[test]
    fn a_folder_is_checked_connected_paired_and_disconnected_from_the_page() {
        let server = server("ui-store-folder");
        let folder = crate::newfile::scratch("ui-store-folder-store");
        let (status, info, _) = ask(&server, "GET", "/api/store", "");
        assert_eq!(status, 200);
        assert_eq!(info.get("store"), Some(&Value::Null));
        assert_eq!(info.str_at("token"), Some(TOKEN));

        // Nothing changes without the page's token, or with GET.
        let named = format!(
            ",\"kind\":\"folder\",\"path\":{:?}",
            folder.to_string_lossy()
        );
        let wrong = format!("{{\"token\":\"nope\"{named}}}");
        assert_eq!(ask(&server, "POST", "/api/store/connect", &wrong).0, 403);
        assert_eq!(ask(&server, "POST", "/api/store/connect", "{}").0, 403);
        assert_eq!(ask(&server, "GET", "/api/store/connect", "").0, 405);
        assert_eq!(ask(&server, "POST", "/api/store", "").0, 405);
        assert!(space::read_config(&server.dir).unwrap().sync.is_empty());
        assert_eq!(
            post(&server, "/api/pair/show", "").0,
            400,
            "no store, no string"
        );
        assert_eq!(
            post(
                &server,
                "/api/store/check",
                ",\"kind\":\"folder\",\"path\":\"relative\""
            )
            .0,
            400
        );

        let (_, check, _) = post(&server, "/api/store/check", &named);
        assert_eq!(
            check.get("lines").and_then(Value::as_array).unwrap().len(),
            7
        );
        assert_eq!(
            check.get("found").and_then(|f| f.str_at("kind")),
            Some("empty")
        );
        assert!(
            space::read_config(&server.dir).unwrap().sync.is_empty(),
            "a check writes nothing"
        );

        let (_, connected, _) = post(&server, "/api/store/connect", &named);
        assert!(flag(&connected, "ok"), "{connected:?}");
        let (_, info, _) = ask(&server, "GET", "/api/store", "");
        let store = info.get("store").unwrap();
        assert_eq!(store.str_at("kind"), Some("folder"));
        assert!(flag(store, "paired"));
        let (_, shown, _) = post(&server, "/api/pair/show", "");
        assert!(shown.str_at("string").unwrap().starts_with("quipu-pair-1-"));
        let (_, current, _) = post(&server, "/api/store/check", ",\"current\":true");
        assert_eq!(
            current.get("found").and_then(|f| f.str_at("kind")),
            Some("empty")
        );

        assert!(flag(&post(&server, "/api/store/disconnect", "").1, "ok"));
        let (_, info, _) = ask(&server, "GET", "/api/store", "");
        assert_eq!(info.get("store"), Some(&Value::Null));
        assert!(
            Keys::load(&server.dir).unwrap().is_some(),
            "the space keeps its key"
        );
    }

    #[test]
    fn a_bucket_is_connected_from_the_page_and_a_second_machine_joins_with_one_string() {
        let stub = Stub::start(Mood::Fine);
        let a = server("ui-store-bucket-a");
        let named = |secret: &str| {
            format!(
                ",\"kind\":\"s3\",\"endpoint\":\"{}\",\"bucket\":\"quipu-test\",\"region\":\"\",\"prefix\":\"mine\",\"access_key\":\"AKIDEXAMPLE\",\"secret\":\"{secret}\"",
                stub.endpoint
            )
        };
        // What is typed wrongly is refused before any request leaves.
        let (status, _, _) = post(&a, "/api/store/check", &named("two\\nlines"));
        assert_eq!(status, 400);
        assert!(stub.heads.lock().unwrap().is_empty());

        let (_, connected, text) = post(&a, "/api/store/connect", &named(SECRET));
        assert!(flag(&connected, "ok"), "{connected:?}");
        assert!(!text.contains(SECRET));
        let (_, info, text) = ask(&a, "GET", "/api/store", "");
        let store = info.get("store").unwrap();
        assert_eq!(store.str_at("kind"), Some("s3"));
        assert_eq!(store.str_at("prefix"), Some("mine"));
        assert_eq!(store.str_at("access_key_tail"), Some("MPLE"));
        assert!(
            !text.contains(SECRET) && !text.contains("AKIDEXAMPLE"),
            "{text}"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(a.dir.join(bucket::KEY_FILE))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }

        // One record on the first machine, sent through the bucket.
        let machine = space::read_config(&a.dir).unwrap().machine_id;
        let version = Version {
            id: 0xaaaa_0000,
            hlc: time::now_ms(),
            machine,
            kind: "decision".into(),
            origin: record::CAPTURED.into(),
            project: "github.com/a/b".into(),
            session: "s-1".into(),
            title: "Staging listens on port 8443".into(),
            what: "Staging listens on port 8443, in full.".into(),
            ..Version::default()
        };
        crate::log::append(&a.dir, machine, &[version]).unwrap();
        let report = sync::cycle(&a.dir).unwrap().unwrap();
        assert_eq!((report.packs_sent, report.versions_sent), (1, 1));
        assert!(
            stub.objects
                .lock()
                .unwrap()
                .keys()
                .all(|key| key.starts_with("mine/"))
        );

        // The second machine is told one string and nothing else.
        let (_, shown, _) = post(&a, "/api/pair/show", "");
        let string = shown.str_at("string").unwrap().to_string();
        assert!(string.starts_with("quipu-pair-2-"));
        let b = server("ui-store-bucket-b");
        sync::pair_join(&b.dir, &mut string.as_bytes()).unwrap();
        let report = sync::cycle(&b.dir).unwrap().unwrap();
        assert_eq!((report.packs_received, report.versions_received), (1, 1));
        let (_, machines, _) = ask(&b, "GET", "/api/machines", "");
        let list = machines.get("machines").and_then(Value::as_array).unwrap();
        assert_eq!(list.len(), 2);
        assert!(
            list.iter()
                .any(|m| !flag(m, "this") && m.num_at("records") == Some(1))
        );
        let mut wrong = string.clone();
        wrong.replace_range(40..41, if &string[40..41] == "0" { "1" } else { "0" });
        assert!(sync::pair_join(&server("ui-store-bucket-c").dir, &mut wrong.as_bytes()).is_err());

        // Keys that the bucket does not take are not kept; the old ones stay.
        let refusing = Stub::start(Mood::BadSignature);
        let c = server("ui-store-bucket-d");
        let (_, refused, text) = post(
            &c,
            "/api/store/connect",
            &named(SECRET).replace(&stub.endpoint, &refusing.endpoint),
        );
        assert!(!flag(&refused, "ok"));
        assert_eq!(refused.str_at("trouble"), Some("keys"));
        assert!(!text.contains(SECRET));
        assert!(space::read_config(&c.dir).unwrap().sync.is_empty());
        assert!(BucketKeys::load(&c.dir).unwrap().is_none());

        let (_, replaced, _) = post(
            &a,
            "/api/store/keys",
            ",\"access_key\":\"AKIDOTHER\",\"secret\":\"another/secret\"",
        );
        assert!(flag(&replaced, "ok"), "{replaced:?}");
        assert_eq!(BucketKeys::load(&a.dir).unwrap().unwrap().tail(), "THER");
    }

    #[test]
    fn keys_checked_against_one_bucket_are_not_kept_for_another() {
        let stub = Stub::start(Mood::Fine);
        let a = server("ui-store-keys-moved");
        let fields = format!(
            ",\"kind\":\"s3\",\"endpoint\":\"{}\",\"bucket\":\"quipu-test\",\"region\":\"\",\"prefix\":\"\",\"access_key\":\"AKIDEXAMPLE\",\"secret\":\"{SECRET}\"",
            stub.endpoint
        );
        assert!(flag(&post(&a, "/api/store/connect", &fields).1, "ok"));
        // The cycle the connect started is over before the next request.
        std::thread::sleep(std::time::Duration::from_millis(200));
        drop(loop {
            match sync::exclusive(&a.dir).unwrap() {
                Some(lock) => break lock,
                None => std::thread::sleep(std::time::Duration::from_millis(20)),
            }
        });
        let line = space::read_config(&a.dir).unwrap().sync;
        // The new keys are checked, then another store is put in while the
        // change waits its turn.
        let held = a.changing.lock().unwrap();
        let seen = stub.heads.lock().unwrap().len();
        let status = std::thread::scope(|scope| {
            let asked = scope.spawn(|| {
                post(
                    &a,
                    "/api/store/keys",
                    ",\"access_key\":\"AKIDOTHER\",\"secret\":\"another/secret\"",
                )
                .0
            });
            while stub.heads.lock().unwrap().len() == seen {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            let moved = line.replace("quipu-test", "quipu-other");
            space::set_sync(&a.dir, Some(&moved)).unwrap();
            drop(held);
            asked.join().unwrap()
        });
        assert_eq!(status, 409);
        assert_eq!(BucketKeys::load(&a.dir).unwrap().unwrap().tail(), "MPLE");
    }

    #[test]
    fn a_cycle_that_fails_leaves_a_note_of_which_kind_and_the_next_good_one_takes_it_away() {
        let stub = Stub::start(Mood::Fine);
        let a = server("ui-store-error");
        let fields = format!(
            ",\"kind\":\"s3\",\"endpoint\":\"{}\",\"bucket\":\"quipu-test\",\"region\":\"\",\"prefix\":\"\",\"access_key\":\"AKIDEXAMPLE\",\"secret\":\"{SECRET}\"",
            stub.endpoint
        );
        assert!(flag(&post(&a, "/api/store/connect", &fields).1, "ok"));
        // The bucket moves to an address nobody answers at.
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let line = space::read_config(&a.dir).unwrap().sync;
        space::set_sync(
            &a.dir,
            Some(&line.replace(&stub.endpoint, &format!("http://127.0.0.1:{port}"))),
        )
        .unwrap();
        assert!(sync::cycle(&a.dir).is_err());
        let (_, info, text) = ask(&a, "GET", "/api/store", "");
        let error = info
            .get("store")
            .and_then(|store| store.get("error"))
            .unwrap();
        assert_eq!(error.str_at("kind"), Some("network"), "{text}");
        assert!(!text.contains(SECRET));
        space::set_sync(&a.dir, Some(&line)).unwrap();
        assert!(sync::cycle(&a.dir).unwrap().is_some());
        let (_, info, _) = ask(&a, "GET", "/api/store", "");
        assert_eq!(
            info.get("store").and_then(|store| store.get("error")),
            Some(&Value::Null)
        );
    }

    #[test]
    fn nothing_changes_while_a_sync_runs_and_two_changes_at_once_leave_one_whole_answer() {
        let stub_a = Stub::start(Mood::Fine);
        let stub_b = Stub::start(Mood::Fine);
        let a = server("ui-store-race");
        let fields = |stub: &Stub, key: &str| {
            format!(
                ",\"kind\":\"s3\",\"endpoint\":\"{}\",\"bucket\":\"quipu-test\",\"region\":\"\",\"prefix\":\"\",\"access_key\":\"{key}\",\"secret\":\"{SECRET}\"",
                stub.endpoint
            )
        };
        // A cycle holds the space: the change is refused, nothing is touched.
        let cycle = sync::exclusive(&a.dir).unwrap().unwrap();
        let (status, _, _) = post(&a, "/api/store/connect", &fields(&stub_a, "AKIDAAAA"));
        assert_eq!(status, 409);
        assert!(space::read_config(&a.dir).unwrap().sync.is_empty());
        assert!(BucketKeys::load(&a.dir).unwrap().is_none());
        drop(cycle);

        // Two at once: whichever is last, the config and the keys are one pair.
        let (one, two) = (fields(&stub_a, "AKIDAAAA"), fields(&stub_b, "AKIDBBBB"));
        std::thread::scope(|scope| {
            for body in [&one, &two] {
                scope.spawn(|| post(&a, "/api/store/connect", body));
            }
        });
        let line = space::read_config(&a.dir).unwrap().sync;
        let tail = BucketKeys::load(&a.dir).unwrap().unwrap().tail();
        let expected = if line.contains(&stub_a.endpoint) {
            "AAAA"
        } else {
            "BBBB"
        };
        assert_eq!(tail, expected, "{line}");
    }

    #[test]
    fn a_path_with_a_line_break_or_a_whole_drive_is_not_a_folder_to_connect() {
        let server = server("ui-store-path");
        for path in ["/tmp/x\\nbackend = other", "/"] {
            let body = format!(",\"kind\":\"folder\",\"path\":\"{path}\"");
            assert_eq!(post(&server, "/api/store/connect", &body).0, 400, "{path}");
        }
        assert!(space::set_sync(&server.dir, Some("folder /x\ndeny_remotes =")).is_err());
        assert!(space::read_config(&server.dir).unwrap().sync.is_empty());
    }

    #[test]
    fn a_key_is_rotated_from_the_page_only_when_the_name_is_typed_and_resources_and_a_rebuild_answer()
     {
        let server = server("ui-store-rotate");
        let folder = crate::newfile::scratch("ui-store-rotate-store");
        let named = format!(
            ",\"kind\":\"folder\",\"path\":{:?}",
            folder.to_string_lossy()
        );
        assert!(flag(&post(&server, "/api/store/connect", &named).1, "ok"));
        assert_eq!(post(&server, "/api/store/rotate", "").0, 400, "no name");
        assert_eq!(
            post(&server, "/api/store/rotate", ",\"name\":\"work\"").0,
            400,
            "another name"
        );
        assert_eq!(Keys::load(&server.dir).unwrap().unwrap().epoch, 1);
        let (status, done, _) = post(&server, "/api/store/rotate", ",\"name\":\"personal\"");
        assert_eq!(status, 200, "{done:?}");
        assert_eq!(done.num_at("epoch"), Some(2));
        assert_eq!(Keys::load(&server.dir).unwrap().unwrap().epoch, 2);
        // While a cycle holds the space the page is told to wait.
        let cycle = sync::exclusive(&server.dir).unwrap().unwrap();
        assert_eq!(
            post(&server, "/api/store/rotate", ",\"name\":\"personal\"").0,
            409
        );
        drop(cycle);

        let (status, res, text) = ask(&server, "GET", "/api/resources", "");
        assert_eq!(status, 200);
        assert_eq!(
            res.get("processes")
                .and_then(Value::as_array)
                .map(<[Value]>::len),
            Some(3)
        );
        assert_eq!(
            res.get("records_by_hour")
                .and_then(Value::as_array)
                .map(<[Value]>::len),
            Some(24)
        );
        assert!(
            res.get("disk").and_then(|d| d.num_at("program")).is_some(),
            "{text}"
        );
        assert!(
            !text.contains(TOKEN),
            "the page's token is not in this answer"
        );

        let (status, rebuilt, _) = post(&server, "/api/index/rebuild", "");
        assert_eq!(status, 200);
        assert!(flag(&rebuilt, "ok"));
        assert_eq!(
            ask(&server, "POST", "/api/index/rebuild", "{}").0,
            403,
            "no token"
        );
    }
}
