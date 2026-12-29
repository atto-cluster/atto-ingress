//! Versioned routing for authenticated, normalized authorities and paths.
use atto_ensemble::Member;
use std::sync::Arc;
pub struct Rule {
    pub host: String,
    pub path: String,
    pub allowed: Vec<u32>,
    pub pool: Vec<Member>,
}
pub struct Policy {
    pub version: u64,
    pub rules: Vec<Rule>,
}
pub struct Pin {
    pub target: u64,
    policy: Arc<Policy>,
}
impl Pin {
    pub fn version(&self) -> u64 {
        self.policy.version
    }
}
#[derive(Default)]
pub struct Router(Option<Arc<Policy>>);
fn canonical(path: &str) -> bool {
    path.starts_with('/')
        && !path.contains("//")
        && !path.contains(['%', '?', '#', '\\'])
        && !path.split('/').any(|x| x == "." || x == "..")
        && path.bytes().all(|b| b.is_ascii_graphic())
}
impl Router {
    pub fn install(&mut self, p: Policy) -> bool {
        if p.version == 0 || self.0.as_ref().is_some_and(|old| old.version >= p.version) {
            return false;
        }
        for (i, r) in p.rules.iter().enumerate() {
            if r.host.is_empty()
                || !canonical(&r.path)
                || (r.path != "/" && r.path.ends_with('/'))
                || p.rules[..i]
                    .iter()
                    .any(|s| s.host.eq_ignore_ascii_case(&r.host) && s.path == r.path)
            {
                return false;
            }
        }
        self.0 = Some(Arc::new(p));
        true
    }
    pub fn select(&self, host: &str, path: &str, region: u32, key: u64) -> Option<Pin> {
        if !canonical(path) {
            return None;
        }
        let policy = self.0.as_ref()?;
        let rule = policy
            .rules
            .iter()
            .filter(|r| {
                r.host.eq_ignore_ascii_case(host)
                    && (r.path == "/"
                        || path == r.path
                        || path
                            .strip_prefix(&r.path)
                            .is_some_and(|s| s.starts_with('/')))
            })
            .max_by_key(|r| r.path.len())?;
        let target = atto_edge::route(&rule.pool, &rule.allowed, region, policy.version, key)?.id;
        Some(Pin {
            target,
            policy: policy.clone(),
        })
    }
}
#[test]
fn specific_routes_never_fall_back_on_denial() {
    let mut r = Router::default();
    let rule = |path: &str, allowed| Rule {
        host: "test.example".into(),
        path: path.into(),
        allowed,
        pool: vec![Member {
            id: 4,
            region: 1,
            generation: 1,
            healthy: true,
            available: 1,
            weight: 1,
            draining: false,
        }],
    };
    assert!(r.install(Policy {
        version: 1,
        rules: vec![rule("/", vec![1]), rule("/private", vec![2])]
    }));
    let pin = r.select("TEST.example", "/privateer", 1, 6).unwrap();
    for path in ["/private", "/private/b", "/private%2fb", "/a/../private"] {
        assert!(r.select("test.example", path, 1, 6).is_none())
    }
    assert!(r.install(Policy {
        version: 2,
        rules: vec![]
    }));
    assert_eq!(pin.version(), 1);
    assert_eq!(pin.target, 4);
    assert!(r.select("test.example", "/", 1, 6).is_none());
}
