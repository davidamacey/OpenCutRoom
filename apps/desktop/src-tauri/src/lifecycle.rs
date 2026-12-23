//! What an exit request means while the server is running: stop it first, wait for that, then go.

use std::sync::{Mutex, PoisonError};

/// The answer to an exit request.
#[derive(Debug, PartialEq, Eq)]
pub enum Exit<T> {
    /// Hold the exit and stop this server.
    Stop(T),
    /// Hold the exit: a stop is already under way.
    Wait,
    /// Let the process exit.
    Go,
}

#[derive(Debug)]
enum State<T> {
    Running(T),
    Stopping,
    Stopped,
}

/// The server's life, from the exit requests' point of view.
#[derive(Debug)]
pub struct Lifecycle<T>(Mutex<State<T>>);

impl<T> Lifecycle<T> {
    /// A running server.
    pub fn new(server: T) -> Self {
        Self(Mutex::new(State::Running(server)))
    }

    /// Handles one exit request.
    pub fn request(&self) -> Exit<T> {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match std::mem::replace(&mut *state, State::Stopping) {
            State::Running(server) => Exit::Stop(server),
            State::Stopping => Exit::Wait,
            State::Stopped => {
                *state = State::Stopped;
                Exit::Go
            }
        }
    }

    /// Records that the stop finished.
    pub fn stopped(&self) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = State::Stopped;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_request_stops_and_later_ones_wait_until_stopped() {
        let life = Lifecycle::new("server");
        assert_eq!(life.request(), Exit::Stop("server"));
        assert_eq!(life.request(), Exit::Wait);
        life.stopped();
        assert_eq!(life.request(), Exit::Go);
    }
}
