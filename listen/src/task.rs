//! One analysis, as far as another thread can end it or ask about it.

#[derive(Default)]
struct State {
    stopped: bool,
    /// Shared by all runs of the analysis, so that none begins after the end of one that was stopped. Not there from the
    /// start, for the library of the networks is loaded later.
    options: Option<std::sync::Arc<ort::session::RunOptions>>,
    loading: Option<ort::session::builder::LoadCanceler>,
    fell_back: bool,
    /// Whether a graphics card can be used, once that was looked up.
    card: Option<bool>,
}

impl State {
    fn check(&self) -> Result<(), scoregen_core::message::Message> {
        if self.stopped {
            return Err("song.cancelled".into());
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct Task(std::sync::Mutex<State>);

impl Task {
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Ends the work at the next opportunity, also in the middle of a network.
    pub fn stop(&self) {
        let mut state = self.state();
        state.stopped = true;
        if let Some(options) = &state.options {
            // Without it, the work ends when this network has come to its end.
            let _ = options.terminate();
        }
        if let Some(loading) = &state.loading {
            let _ = loading.cancel();
        }
    }

    pub fn is_stopped(&self) -> bool {
        self.state().stopped
    }

    pub fn check(&self) -> Result<(), scoregen_core::message::Message> {
        self.state().check()
    }

    /// To run a network with.
    pub(crate) fn options(&self) -> Result<std::sync::Arc<ort::session::RunOptions>, scoregen_core::message::Message> {
        // Under one lock with the rest, or a stop in between would find no options to end.
        let mut state = self.state();
        state.check()?;
        if let Some(options) = &state.options {
            return Ok(options.clone());
        }
        let options = std::sync::Arc::new(ort::session::RunOptions::new().map_err(crate::model::words)?);
        state.options = Some(options.clone());
        Ok(options)
    }

    /// To be told before a network is loaded with this.
    pub(crate) fn loads(
        &self,
        builder: &ort::session::builder::SessionBuilder,
    ) -> Result<(), scoregen_core::message::Message> {
        let mut state = self.state();
        state.check()?;
        state.loading = Some(builder.canceler());
        Ok(())
    }

    /// Whether any network was run.
    pub fn has_run(&self) -> bool {
        self.state().options.is_some()
    }

    /// Whether something had to be done on the processor that was meant for the graphics card of this machine.
    pub fn fell_back(&self) -> bool {
        self.state().fell_back
    }

    /// Looks up before the first network whether there is a usable graphics card, so that nobody waits without knowing.
    pub fn look_for_card(&self, is_there: impl FnOnce() -> bool) {
        if self.state().card.is_some() {
            return;
        }
        // Not under the lock, for this may take a moment, and the list of songs asks about the task.
        let found = is_there();
        self.state().card = Some(found);
    }

    /// Whether the processor does what is meant for a graphics card, because there is none or because it failed.
    pub fn is_on_processor(&self) -> bool {
        let state = self.state();
        state.fell_back || state.card == Some(false)
    }

    /// Does again on the processor what failed on the graphics card, but not what failed because it was stopped.
    pub(crate) fn or_on_processor<T>(
        &self,
        on_card: Result<T, scoregen_core::message::Message>,
        on_processor: impl FnOnce() -> Result<T, scoregen_core::message::Message>,
    ) -> Result<T, scoregen_core::message::Message> {
        let Err(error) = on_card else {
            return on_card;
        };
        {
            let mut state = self.state();
            state.check()?;
            state.fell_back |= error != crate::model::NO_CARD.into();
        }
        on_processor()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn what_the_card_cannot_do_is_done_on_the_processor() {
        let task = super::Task::default();
        assert_eq!(task.or_on_processor(Ok(1), || Ok(2)), Ok(1));
        assert!(!task.fell_back());
        assert_eq!(task.or_on_processor(Err("error.use-model".into()), || Ok(2)), Ok(2));
        assert!(task.fell_back());
    }

    #[test]
    fn a_machine_without_a_card_does_not_fall_back() {
        let task = super::Task::default();
        assert_eq!(task.or_on_processor(Err(crate::model::NO_CARD.into()), || Ok(2)), Ok(2));
        assert!(!task.fell_back());
        // Nor does it take back an earlier failure.
        let failed: Result<i32, _> = Err("error.use-model".into());
        assert_eq!(task.or_on_processor(failed, || Ok(2)), Ok(2));
        assert_eq!(task.or_on_processor(Err(crate::model::NO_CARD.into()), || Ok(2)), Ok(2));
        assert!(task.fell_back());
    }

    #[test]
    fn it_is_known_before_the_first_network_that_the_processor_does_the_work() {
        let task = super::Task::default();
        assert!(!task.is_on_processor(), "nothing was looked up yet");
        task.look_for_card(|| false);
        assert!(task.is_on_processor());
        assert!(!task.fell_back(), "a machine without a card did not fail");
        task.look_for_card(|| panic!("it is looked up once"));
    }

    #[test]
    fn with_a_card_the_processor_only_does_the_work_after_a_failure() {
        let task = super::Task::default();
        task.look_for_card(|| true);
        assert_eq!(task.or_on_processor(Ok(1), || Ok(2)), Ok(1));
        assert!(!task.is_on_processor());
        assert_eq!(task.or_on_processor(Err("error.use-model".into()), || Ok(2)), Ok(2));
        assert!(task.is_on_processor());
    }

    #[test]
    fn what_was_stopped_is_not_done_on_the_processor() {
        let task = super::Task::default();
        task.stop();
        let failed: Result<(), _> = Err("error.use-model".into());
        let found = task.or_on_processor(failed, || panic!("it goes on after the end"));
        assert_eq!(found, Err("song.cancelled".into()));
        assert!(!task.fell_back());
    }

    #[test]
    fn nothing_runs_after_the_end() {
        let task = super::Task::default();
        assert!(task.check().is_ok());
        task.stop();
        assert!(task.options().is_err());
        assert!(!task.has_run());
    }
}
