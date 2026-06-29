use std::{
    collections::HashMap,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub const SESSION_COOKIE_NAME: &str = "session_id";

#[derive(Debug, Clone)]
pub struct Session {
    pub id: String,
    expires_at: Instant,
}

#[derive(Debug, Clone)]
pub struct SessionLookup {
    pub id: String,
    pub created: bool,
}

#[derive(Debug)]
pub struct SessionVault {
    sessions: HashMap<String, Session>,
    pub ttl: Duration,
    next_id: u64,
}

impl SessionVault {
    pub fn new(ttl: Duration) -> Self {
        Self {
            sessions: HashMap::new(),
            ttl,
            next_id: 0,
        }
    }

    pub fn get_or_create(&mut self, cookies: &HashMap<String, String>) -> SessionLookup {
        let now = Instant::now();

        if let Some(id) = cookies.get(SESSION_COOKIE_NAME) {
            if let Some(session) = self.sessions.get(id) {
                if now < session.expires_at {
                    return SessionLookup {
                        id: session.id.clone(),
                        created: false,
                    };
                }
            }

            self.sessions.remove(id);
        }

        self.create_session(now)
    }

    fn create_session(&mut self, now: Instant) -> SessionLookup {
        let id = self.next_session_id();
        let session = Session {
            id: id.clone(),
            expires_at: now + self.ttl,
        };

        self.sessions.insert(id.clone(), session);

        SessionLookup { id, created: true }
    }

    fn next_session_id(&mut self) -> String {
        self.next_id += 1;
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);

        format!("{nanos:x}{:x}", self.next_id)
    }
}

impl Default for SessionVault {
    fn default() -> Self {
        Self::new(Duration::from_secs(60 * 60))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_new_session_without_cookie() {
        let mut vault = SessionVault::new(Duration::from_secs(60));
        let cookies = HashMap::new();

        let session = vault.get_or_create(&cookies);

        assert!(session.created);
        assert!(!session.id.is_empty());
    }

    #[test]
    fn reuses_valid_session_cookie() {
        let mut vault = SessionVault::new(Duration::from_secs(60));
        let first = vault.get_or_create(&HashMap::new());
        let mut cookies = HashMap::new();
        cookies.insert(SESSION_COOKIE_NAME.to_string(), first.id.clone());

        let second = vault.get_or_create(&cookies);

        assert!(!second.created);
        assert_eq!(second.id, first.id);
    }

    #[test]
    fn replaces_expired_session_cookie() {
        let mut vault = SessionVault::new(Duration::from_secs(0));
        let first = vault.get_or_create(&HashMap::new());
        let mut cookies = HashMap::new();
        cookies.insert(SESSION_COOKIE_NAME.to_string(), first.id.clone());

        let second = vault.get_or_create(&cookies);

        assert!(second.created);
        assert_ne!(second.id, first.id);
    }
}
