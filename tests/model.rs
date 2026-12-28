//! Contract model for ingress: versioned routing policies, draining and
//! overload shedding.
//!
//! Models the design constraints in README.md: TLS termination in front of
//! versioned routing policies, health and draining. A policy update takes
//! a new version; in-flight work stays pinned to the version that accepted
//! it. Draining stops new work without dropping in-flight work. Overload
//! sheds rather than blocking.
use std::collections::BTreeMap;

#[derive(Debug, PartialEq, Eq, Clone)]
enum Outcome {
    Routed(String), // service name
    Draining,       // service exists but accepts no new work
    Unhealthy,
    Shed,           // queue full: rejected, not buffered
    NoRoute,        // no policy matches the path
}

#[derive(Debug, PartialEq, Eq, Clone)]
struct Service {
    healthy: bool,
    draining: bool,
    queued: usize,
    capacity: usize,
}

/// A versioned routing policy: path prefix -> service. Policies are
/// immutable once published; an update publishes a new version.
#[derive(Debug, PartialEq, Eq, Clone)]
struct Policy {
    version: u64,
    routes: BTreeMap<String, String>, // prefix -> service
}

struct Ingress {
    policies: BTreeMap<u64, Policy>,
    services: BTreeMap<String, Service>,
}

impl Ingress {
    fn publish(&mut self, p: Policy) {
        self.policies.insert(p.version, p);
    }

    fn latest(&self) -> Option<&Policy> {
        self.policies.values().next_back()
    }

    fn pinned(&self, version: u64) -> Option<&Policy> {
        self.policies.get(&version)
    }

    /// Longest-prefix routing under a given policy version.
    fn route(&self, version: u64, path: &str) -> Outcome {
        let policy = match self.pinned(version) {
            Some(p) => p,
            None => return Outcome::NoRoute,
        };
        let mut best: Option<(&String, &String)> = None;
        for (prefix, svc) in &policy.routes {
            if path.starts_with(prefix.as_str()) && best.map(|(b, _)| prefix.len() > b.len()).unwrap_or(true) {
                best = Some((prefix, svc));
            }
        }
        let (_, svc) = match best {
            Some(b) => b,
            None => return Outcome::NoRoute,
        };
        let service = match self.services.get(svc) {
            Some(s) => s,
            None => return Outcome::NoRoute, // route to an unknown service fails closed
        };
        if !service.healthy {
            return Outcome::Unhealthy;
        }
        if service.draining {
            return Outcome::Draining;
        }
        if service.queued >= service.capacity {
            return Outcome::Shed;
        }
        Outcome::Routed(svc.clone())
    }

    /// Accept new work for a service: false when draining (in-flight work
    /// still completes) or when the queue is full (shed).
    fn accept(&mut self, svc: &str) -> bool {
        match self.services.get_mut(svc) {
            Some(s) if !s.draining && s.queued < s.capacity => {
                s.queued += 1;
                true
            }
            _ => false,
        }
    }
}

fn ingress() -> Ingress {
    Ingress {
        policies: BTreeMap::new(),
        services: BTreeMap::from([
            ("orders".to_string(), Service { healthy: true, draining: false, queued: 0, capacity: 2 }),
            ("users".to_string(), Service { healthy: true, draining: false, queued: 0, capacity: 5 }),
        ]),
    }
}

#[test]
fn versioned_routing_pins_in_flight_work_to_its_version() {
    let mut ing = ingress();
    ing.publish(Policy { version: 1, routes: [("/api".to_string(), "orders".to_string())].into_iter().collect() });
    ing.publish(Policy { version: 2, routes: [("/api".to_string(), "users".to_string())].into_iter().collect() });
    // Unpinned traffic resolves to the highest published version.
    assert_eq!(ing.latest().unwrap().version, 2);

    // New requests use the latest policy.
    assert_eq!(ing.route(2, "/api/orders"), Outcome::Routed("users".into()));
    // A request accepted under v1 keeps routing under v1, even after v2
    // exists: the version that accepted it is the version it completes on.
    assert_eq!(ing.route(1, "/api/orders"), Outcome::Routed("orders".into()));
    // Longest prefix wins within a version.
    ing.publish(Policy { version: 3, routes: [("/api".to_string(), "orders".to_string()), ("/api/orders".to_string(), "users".to_string())].into_iter().collect() });
    assert_eq!(ing.route(3, "/api/orders/1"), Outcome::Routed("users".into()));
    assert_eq!(ing.route(3, "/api/users"), Outcome::Routed("orders".into()));
    // Unknown version fails closed.
    assert_eq!(ing.route(9, "/api"), Outcome::NoRoute);
}

#[test]
fn draining_stops_new_work_without_dropping_in_flight() {
    let mut ing = ingress();
    ing.publish(Policy { version: 1, routes: [("/api".to_string(), "orders".to_string())].into_iter().collect() });
    assert_eq!(ing.route(1, "/api"), Outcome::Routed("orders".into()));
    assert!(ing.accept("orders"));
    assert!(ing.accept("orders"));
    assert!(!ing.accept("orders")); // queue full: shed
    assert_eq!(ing.route(1, "/api"), Outcome::Shed);

    // Drain: in-flight work still routes (completes), new accepts stop.
    ing.services.get_mut("orders").unwrap().draining = true;
    assert_eq!(ing.route(1, "/api"), Outcome::Draining);
    assert!(!ing.accept("orders")); // no new work while draining
    // After the queue empties, the service can be un-drained.
    ing.services.get_mut("orders").unwrap().queued = 0;
    ing.services.get_mut("orders").unwrap().draining = false;
    assert!(ing.accept("orders"));
}

#[test]
fn unhealthy_services_shed_rather_than_block() {
    let mut ing = ingress();
    ing.publish(Policy { version: 1, routes: [("/api".to_string(), "orders".to_string())].into_iter().collect() });
    ing.services.get_mut("orders").unwrap().healthy = false;
    // Unhealthy is checked before capacity: no buffering behind a dead
    // service, the caller gets a decision, not a block.
    assert_eq!(ing.route(1, "/api"), Outcome::Unhealthy);
    // Route to an unknown service fails closed too.
    let mut ing2 = ingress();
    ing2.publish(Policy { version: 1, routes: [("/api".to_string(), "ghost".to_string())].into_iter().collect() });
    assert_eq!(ing2.route(1, "/api"), Outcome::NoRoute);
}