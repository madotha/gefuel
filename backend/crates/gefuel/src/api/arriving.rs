//! Large bodies on their way in (an import, a photo): what is held in memory is limited before anything of them
//! is read, and nobody holds a place by sending slowly.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use uuid::Uuid;

use crate::error::ApiError;

/// All users together. With at most 4 MiB each (`web.rs`).
const PLACES: usize = 8;
/// One user: a request and its repeat. So nobody takes the places of all others.
const PER_USER: usize = 2;
/// When to ask again while there is no place.
const RETRY_AFTER_SECS: u64 = 10;

/// The large bodies being read now, by user.
#[derive(Debug, Default)]
pub struct Arriving(Mutex<HashMap<Uuid, usize>>);

/// Gives the place back, also when the request is given up.
#[derive(Debug)]
struct Place {
    all: Arc<Arriving>,
    user: Uuid,
}

impl Arriving {
    /// Reads a body with `read`, if there is a place for it, and for at most `within`.
    pub async fn receive<T>(
        self: &Arc<Self>,
        user: Uuid,
        within: Duration,
        read: impl Future<Output = Result<T, ApiError>>,
    ) -> Result<T, ApiError> {
        let _place = self.enter(user)?;
        tokio::time::timeout(within, read)
            .await
            .map_err(|_| ApiError::MalformedBody)?
    }

    fn enter(self: &Arc<Self>, user: Uuid) -> Result<Place, ApiError> {
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if all.get(&user).is_some_and(|own| *own >= PER_USER) {
            return Err(ApiError::TooManyRequests {
                retry_after_secs: RETRY_AFTER_SECS,
            });
        }
        if all.values().sum::<usize>() >= PLACES {
            return Err(ApiError::Busy {
                retry_after_secs: RETRY_AFTER_SECS,
            });
        }
        *all.entry(user).or_insert(0) += 1;
        Ok(Place {
            all: Arc::clone(self),
            user,
        })
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let mut all = self.all.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(own) = all.get_mut(&self.user) {
            *own -= 1;
            if *own == 0 {
                all.remove(&self.user);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(number: u128) -> Uuid {
        Uuid::from_u128(number)
    }

    #[test]
    fn a_user_has_two_places_and_all_have_eight() {
        let all = Arc::<Arriving>::default();
        let mut held = Vec::new();
        for number in 0..4 {
            held.push(all.enter(user(number)).unwrap());
            held.push(all.enter(user(number)).unwrap());
            assert!(matches!(
                all.enter(user(number)),
                Err(ApiError::TooManyRequests { .. })
            ));
        }
        assert!(matches!(all.enter(user(9)), Err(ApiError::Busy { .. })));
        held.pop();
        held.push(all.enter(user(9)).unwrap());
        held.clear();
        assert!(all.0.lock().unwrap().is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn a_body_that_never_ends_gives_its_place_back() {
        let all = Arc::<Arriving>::default();
        let never = std::future::pending::<Result<(), ApiError>>();
        let reply = all.receive(user(1), Duration::from_secs(60), never).await;
        assert!(matches!(reply, Err(ApiError::MalformedBody)));
        assert!(all.0.lock().unwrap().is_empty());
    }
}
