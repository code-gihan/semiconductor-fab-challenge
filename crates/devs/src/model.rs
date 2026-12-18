use std::any::Any;

use des_engine::SimTime;

/// Port number of a model. Each model documents the meaning of its ports; indexed port families
/// (one port per sub-component) use `base + index`.
pub type Port = u32;

/// Output bag collected by the output function `λ` of one internal event.
pub struct Outbox<M> {
    messages: Vec<(Port, M)>,
}

impl<M> Outbox<M> {
    pub(crate) fn new() -> Self {
        Self {
            messages: Vec::new(),
        }
    }

    /// Emits `message` on output port `port`.
    pub fn send(&mut self, port: Port, message: M) {
        self.messages.push((port, message));
    }

    pub(crate) fn take(&mut self) -> Vec<(Port, M)> {
        std::mem::take(&mut self.messages)
    }

    /// Hands back a drained buffer, so its allocation is reused by the next `λ`.
    pub(crate) fn restore(&mut self, mut buffer: Vec<(Port, M)>) {
        buffer.clear();
        self.messages = buffer;
    }
}

/// Atomic model `M = <X, Y, S, δext, δint, λ, ta>` of Classic DEVS.
///
/// * `time_advance` is `ta(s)`; `None` is infinity: the model is passive and waits for input.
/// * `output` is `λ(s)`. It takes `&self`, so producing outputs never changes the state.
/// * `internal_transition` is `δint(s)`, called right after `λ` at the scheduled time.
/// * `external_transition` is `δext((s, e), x)` for one input `x` arriving on `port` after
///   `elapsed` time since the last transition.
///
/// Both transitions also receive the absolute time `now`, the information the total state
/// `(s, e)` carries, so models can keep absolute timestamps.
///
/// An input can arrive at the very instant the receiver is itself scheduled (`elapsed == ta(s)`).
/// The simulator then applies `δext` and asks for `ta` again, so a model that keeps absolute due
/// times in its state and derives `ta` from them never loses such an internal event.
pub trait Atomic<M>: Any {
    fn time_advance(&self) -> Option<SimTime>;
    fn output(&self, outbox: &mut Outbox<M>);
    fn internal_transition(&mut self, now: SimTime);
    fn external_transition(&mut self, now: SimTime, elapsed: SimTime, port: Port, message: M);
}
