use adw::subclass::prelude::*;
use gtk::{glib, prelude::*};
use ruma::events::poll::unstable_start::UnstablePollAnswer;

mod imp {
    use std::cell::RefCell;

    use super::*;

    #[derive(Debug, Default, glib::Properties)]
    #[properties(wrapper_type = super::PollOption)]
    pub struct PollOption {
        /// The Poll Answer
        #[property(get, construct_only)]
        answer: RefCell<Option<String>>,
        /// The unique ID of the answer
        #[property(get, construct_only)]
        id: RefCell<Option<String>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PollOption {
        const NAME: &'static str = "ContentPollOption";
        type Type = super::PollOption;
    }

    #[glib::derived_properties]
    impl ObjectImpl for PollOption {}
    impl PollOption {}
}

glib::wrapper! {
    /// The data for an option in a poll
    pub struct PollOption(ObjectSubclass<imp::PollOption>);
}

impl PollOption {
    /// Constructs a new `PollOption` with the given `UnstablePollAnswer`
    pub fn new(poll_answer: UnstablePollAnswer) -> Self {
        glib::Object::builder()
            .property("answer", poll_answer.text)
            .property("id", poll_answer.id)
            .build()
    }
}
