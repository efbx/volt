/// A job for a session's thread, run with the state that lives there.
pub(super) type Job<T> = Box<dyn FnOnce(&T) + Send>;
