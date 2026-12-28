//! From ordered folder events and bounded helper answers to committed word search.
pub mod ahead;
mod citations;
mod locations;
pub use jsr_record::clock;
pub use locations::{Location, Member, MemberText, SourceSpan, member_texts};
mod identity;
pub mod kind_words;
pub use citations::{AskedTime, CitedLine, WordRole, read_times_with, read_words_with};
pub mod decide;
mod unseen;
pub use jsr_record::Hidden;
pub use unseen::{Unseen, unseen};
pub mod helper;
pub use jsr_scans::json;
mod listen_options;
mod look_options;
mod meaning;
mod messages;
pub use listen_options::ListenOptions;
pub use look_options::LookOptions;
pub use meaning::{MeaningModel, MeaningOptions, MeaningUnavailable, meaning_coverage_json};
pub use messages::is_mailbox;
mod model;
mod options;
mod pieces;
mod run;
mod shares;
mod slice;
pub use slice::{PriorStop, Progress, RunBounds, RunFacts, Slice, SliceEnd, WorkStage};
mod text_slice;
pub use text_slice::{TextSlice, TextWindow};
mod view;
pub use jsr_store::{Error, Kind, Result};
pub use model::{Folder, Place, Served, Summary, hex, place_key};
pub use options::{Bounds, Options, SecondReader, TABLE_LEVEL0_FILES};
pub use run::{
    Engine, FolderSource, Forgetting, GeneratedSource, Input, Source, SourceEvent, SourceFile,
    canonical_folders, format_path, saved_in_older_form, saved_personal_form, time_now, typed_path,
};
/// The kinds of a video that was looked at, by so many frames, and of a recording that was heard.
pub use run::{FILM, FRAMES, SOUND, heard_times, unheard};
pub use run::{FORM as ENGINE_FORM, PERSONAL_FORM as PERSONAL_ENGINE_FORM};
pub use view::{
    Chosen, ChosenFile, DisplayContext, DisplayText, Hit, Index, MailDays, MailEntry, MailList,
    MailNear, MailPlace, MailSeen, MailsAsked, MailsFrom, MatchedPassage, OwnTime, OwnTimes,
    SavedCreator, SavedMailScanLabels, SavedPropertyValue, SearchFilter, SearchOrder, SearchScope,
    SheetCell, SheetExcerpt, SheetFocus, Typed, Within, WordGroups, WordList, head_lines, mail_at,
    mail_name, path_fields,
};
pub use view::{has_query_quotes, own_lines, whole_other, without_phrase_quotes};
pub(crate) fn damage(message: impl Into<String>) -> Error {
    Error::new(Kind::Damaged, message)
}
pub(crate) fn usage(message: impl Into<String>) -> Error {
    Error::new(Kind::Usage, message)
}
/// The scans part's failures keep their kinds: damage, a usage error, or the system's own
/// failure as the store names it.
pub(crate) fn scan_error(error: jsr_scans::Error) -> Error {
    match error {
        jsr_scans::Error::Damaged(m) => damage(m),
        jsr_scans::Error::Usage(m) => usage(m),
        jsr_scans::Error::Operation(m) => Error::new(Kind::Io, m),
        jsr_scans::Error::Io(e) => e.into(),
    }
}
/// A failure of the store that passed through a word piece's reading keeps its kind: damage
/// stays damage, and a commit that is gone stays gone.
pub(crate) fn word_error(error: jsr_wordindex::Error) -> Error {
    match error {
        jsr_wordindex::Error::AnotherForm => Error::new(Kind::AnotherForm, error.to_string()),
        jsr_wordindex::Error::NewerForm => Error::new(
            Kind::AnotherForm,
            format!("{} (index-refused, {error})", jsr_store::NEWER_DATA),
        ),
        jsr_wordindex::Error::Io(e) if plant("store-failure-kind-lost") => e.into(),
        jsr_wordindex::Error::Io(e) => match e.downcast::<Error>() {
            Ok(store) => store,
            Err(e) => e.into(),
        },
        e => damage(e.to_string()),
    }
}
pub fn plant(name: &str) -> bool {
    #[cfg(feature = "planted")]
    {
        std::env::var("JSR_PLANT").ok().as_deref() == Some(name)
    }
    #[cfg(not(feature = "planted"))]
    {
        let _ = name;
        false
    }
}
