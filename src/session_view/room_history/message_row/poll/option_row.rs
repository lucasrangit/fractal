use adw::{prelude::*, subclass::prelude::*};
use gtk::{gio, glib, glib::clone};

use super::{poll_option::PollOption, voters_list::VoterList};
use crate::{
    components::OverlappingAvatars, i18n::ngettext_f, session::Member, session_view::PillSourceExt,
    utils::bool_to_accessible_tristate,
};

mod imp {
    use std::cell::{Cell, RefCell};

    use glib::subclass::InitializingObject;

    use super::*;

    #[derive(Debug, Default, gtk::CompositeTemplate, glib::Properties)]
    #[template(
        resource = "/org/gnome/Fractal/ui/session_view/room_history/message_row/poll/option_row.ui"
    )]
    #[properties(wrapper_type = super::OptionRow)]
    pub struct OptionRow {
        /// The check to let user to submit vote to option.
        #[template_child]
        check: TemplateChild<gtk::CheckButton>,
        /// The label of the option text, shown to user.
        #[template_child]
        option_label: TemplateChild<gtk::Label>,
        #[template_child]
        voter_avatars: TemplateChild<OverlappingAvatars>,
        /// If the user can view the results of the poll before it ends or not.
        #[property(get, set = Self::set_disclosed, explicit_notify)]
        disclosed: Cell<bool>,
        /// The Poll Option the option row presents.
        #[property(get, set = Self::set_poll_option, explicit_notify)]
        poll_option: RefCell<Option<PollOption>>,
        /// List of voters for the option.
        #[property(get)]
        voters: VoterList,
        /// Maximum number of voters the option can recieve
        #[property(get, set = Self::set_max_selections, explicit_notify)]
        max_selections: Cell<u32>,
        /// If the poll is finished, and can no longer be voted on.
        #[property(get, set = Self::set_finished, explicit_notify)]
        finished: Cell<bool>,
        /// If the option is one of the winners in the poll.
        #[property(get, set = Self::set_winner, explicit_notify)]
        winner: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for OptionRow {
        const NAME: &'static str = "ContentPollOptionRow";
        type Type = super::OptionRow;
        type ParentType = gtk::ListBoxRow;
        type Interfaces = (gtk::Actionable,);

        fn class_init(klass: &mut Self::Class) {
            Self::bind_template(klass);
            Self::bind_template_callbacks(klass);
        }

        fn instance_init(obj: &InitializingObject<Self>) {
            obj.init_template();
        }
    }

    #[glib::derived_properties]
    impl ObjectImpl for OptionRow {
        fn constructed(&self) {
            self.parent_constructed();
            let obj = self.obj();

            self.check.connect_active_notify(clone!(
                #[weak]
                obj,
                move |check| {
                    obj.update_state(&[gtk::accessible::State::Checked(
                        bool_to_accessible_tristate(check.is_active()),
                    )]);
                }
            ));
            obj.update_state(&[gtk::accessible::State::Checked(
                bool_to_accessible_tristate(self.check.is_active()),
            )]);
        }
    }
    impl WidgetImpl for OptionRow {}
    impl ListBoxRowImpl for OptionRow {}

    impl ActionableImpl for OptionRow {
        fn action_name(&self) -> Option<glib::GString> {
            self.check.action_name()
        }

        fn action_target_value(&self) -> Option<glib::Variant> {
            self.check.action_target_value()
        }

        fn set_action_name(&self, name: Option<&str>) {
            self.check.set_action_name(name);
        }

        fn set_action_target_value(&self, value: Option<&glib::Variant>) {
            self.check.set_action_target(value);
        }
    }

    #[gtk::template_callbacks]
    impl OptionRow {
        /// Format votes cast label.
        #[template_callback]
        fn format_count_label(&self, votes: u32) -> String {
            ngettext_f(
                // Translators: Do NOT translate the content between '{' and '}',
                // this is a variable name.
                "1 Vote",
                "{votes} Votes",
                votes,
                &[("votes", &votes.to_string())],
            )
        }

        /// Show check only if the poll has finished, and the current
        /// poll is one of the winners in the poll.
        #[template_callback]
        fn is_winner(&self, _finished: bool, _winner: bool) -> bool {
            self.finished.get() && self.winner.get()
        }

        /// Show results if the poll is disclosed, or has finished.
        #[template_callback]
        fn view_results(&self, _disclosed: bool, _finished: bool) -> bool {
            self.disclosed.get() || self.finished.get()
        }

        /// Set if the poll is disclosed or not.
        fn set_disclosed(&self, disclosed: bool) {
            if self.disclosed.get() == disclosed {
                return;
            }

            self.disclosed.set(disclosed);
            self.obj().notify_disclosed();
        }

        /// Set if the poll has finished or not.
        fn set_finished(&self, finished: bool) {
            if self.finished.get() == finished {
                return;
            }

            self.finished.set(finished);
            self.obj().notify_finished();
        }

        /// Set if the option is the winner in the poll or not.
        fn set_winner(&self, winner: bool) {
            if self.winner.get() == winner {
                return;
            }

            self.winner.set(winner);
            self.obj().notify_winner();
        }

        /// Set the voters on a poll and setup
        /// the avatars on the rows.
        pub(crate) fn setup_voters(&self, members: Vec<Member>) {
            self.voters.update(members.clone());

            let voters_list = gio::ListStore::new::<Member>();
            voters_list.extend_from_slice(members.as_slice());

            self.voter_avatars.bind_model(Some(&voters_list), |item| {
                item.downcast_ref::<Member>()
                    .expect("typing list item should be a member")
                    .avatar_data()
            });
        }

        /// Select the poll when it is activated using the keyboard
        pub(crate) fn activate_option_row(&self) {
            self.check.activate();
        }

        /// Set answer the poll represents.
        pub(crate) fn set_poll_option(&self, poll_option: Option<PollOption>) {
            if *self.poll_option.borrow() == poll_option {
                return;
            }

            self.poll_option.replace(poll_option);

            self.obj().notify_poll_option();
        }

        /// Set the user's selected option.
        pub(crate) fn set_max_selections(&self, max_selections: u32) {
            if self.max_selections.get() == max_selections {
                return;
            }

            self.max_selections.set(max_selections);
            self.obj().notify_max_selections();
        }
    }
}

glib::wrapper! {
    /// An `AdwActionRow` to display an option and its votes in a poll
    pub struct OptionRow(ObjectSubclass<imp::OptionRow>)
        @extends gtk::Widget, gtk::ListBoxRow,
        @implements gtk::Accessible, gtk::Actionable, gtk::Buildable, gtk::ConstraintTarget;
}

impl OptionRow {
    /// Create new option row.
    pub fn new() -> Self {
        glib::Object::new()
    }

    /// Set answer the poll represents.
    pub fn activate_option_row(&self) {
        self.imp().activate_option_row();
    }

    /// Set the voters on a poll and setup
    /// the avatars on the rows.
    pub fn setup_voters(&self, members: Vec<Member>) {
        self.imp().setup_voters(members);
    }
}

impl Default for OptionRow {
    fn default() -> Self {
        Self::new()
    }
}
