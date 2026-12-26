//! Only requests submitted with an ID from the Settings form register here.
//! A closing dialog must never cancel a scheduled refresh or a different job.
use std::sync::Mutex;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

static ACTIVE: Mutex<Option<(Uuid, CancellationToken)>> = Mutex::new(None);

pub(super) struct Request {
    id: Option<Uuid>,
    pub(super) cancel: CancellationToken,
}

impl Request {
    pub(super) fn begin(id: Option<Uuid>) -> Result<Self, String> {
        let cancel = CancellationToken::new();
        if let Some(id) = id {
            let mut current = ACTIVE
                .lock()
                .map_err(|_| "The refresh state is unavailable.")?;
            if current.is_some() {
                return Err("Another Settings refresh is still finishing.".into());
            }
            *current = Some((id, cancel.clone()));
        }
        Ok(Self { id, cancel })
    }
    pub(super) fn finish<T>(&self, result: Result<T, String>) -> Result<T, String> {
        if self.cancel.is_cancelled() {
            Err("Refresh stopped. Items already saved are still available.".into())
        } else {
            result
        }
    }
}
impl Drop for Request {
    fn drop(&mut self) {
        if let Some(id) = self.id
            && let Ok(mut current) = ACTIVE.lock()
            && current.as_ref().is_some_and(|(key, _)| *key == id)
        {
            current.take();
        }
    }
}
fn stop(id: Option<Uuid>) -> bool {
    if let Ok(current) = ACTIVE.lock()
        && let Some((key, token)) = current.as_ref()
        && id.is_none_or(|id| id == *key)
    {
        token.cancel();
        return true;
    }
    false
}
pub(crate) fn page_closed() {
    stop(None);
}

#[tauri::command]
pub fn cancel_source_refresh(request_id: Uuid) -> bool {
    stop(Some(request_id))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_active_settings_request_can_be_stopped() {
        let id = Uuid::new_v4();
        let other = Uuid::new_v4();
        let unrelated = Request::begin(None).unwrap();
        let request = Request::begin(Some(id)).unwrap();
        assert!(Request::begin(Some(other)).is_err());
        assert!(!cancel_source_refresh(other));
        assert!(!request.cancel.is_cancelled());
        assert!(cancel_source_refresh(id));
        assert!(request.finish(Ok(())).is_err());
        assert!(!unrelated.cancel.is_cancelled());
        drop(request);
        let replacement = Request::begin(Some(other)).unwrap();
        assert!(!cancel_source_refresh(id));
        assert!(!replacement.cancel.is_cancelled());
        page_closed();
        assert!(replacement.cancel.is_cancelled());
    }
}
