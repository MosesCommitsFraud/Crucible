//! Wire protocol between the Crucible daemon and its clients: frames, the handshake, messages and the
//! data model they carry. This crate does no input or output.

pub mod acp;
pub mod action;
pub mod blob;
pub mod defaults;
pub mod file_quotes;
pub mod flow;
pub mod frame;
pub mod generators;
pub mod goals;
mod guides;
pub mod hello;
pub mod hosts;
pub mod ids;
pub mod issues;
pub mod links;
pub mod machine;
pub mod message;
pub mod model;
pub mod named;
pub mod pages;
mod pasted;
pub mod profiles;
pub mod pulls;
pub mod queue;
pub mod quotes;
pub mod repos;
pub mod secrets;
mod senders;
pub mod strain;
pub mod terminal;
pub mod trees;
pub mod wishes;
mod writing;

pub use acp::*;
pub use action::{ActionSign, ProjectAction};
pub use blob::Blob;
pub use defaults::{Chosen, Day, Defaults, Later, Start, Videos};
pub use file_quotes::{FileQuote, file_quotes_apart, file_quotes_in};
pub use flow::{Flow, FlowAgent, FlowPhase};
pub use frame::{Channel, Decoder, Frame, FrameError};
pub use generators::{Generator, GeneratorKind, KNOWN_GENERATORS, OTHER_GENERATOR};
pub use goals::{GOAL, Goal, GoalState, GoalWish, NO_GOAL};
pub use guides::{Attention, Covered, Excerpt, Guide, GuideNow, GuideRun, Note, Stop, Weighs};
pub use hello::{Hello, Incompatible, PROTOCOL};
pub use hosts::{HostAccount, HostChoice, HostKind, HostSeen, HostSign, account_on};
pub use ids::{CommandId, HandoverId, ItemId, ProfileId, ProjectId, RequestId, TerminalId, ThreadId, TurnId};
pub use issues::*;
pub use links::{NamedMachine, NamedModel, NamedThread, machines_in, models_in, threads_in};
pub use message::{Call, ClientMessage, Failure, FailureKind, OwnTool, Reason, Reply, ServerMessage};
pub use model::*;
pub use named::skills_in;
pub use pages::{
    Asking, BrowserAnswer, BrowserAsk, BrowserChoice, BrowserChoices, BrowserColors, BrowserDownload,
    BrowserIcon, BrowserPointer, BrowserTaken, BrowserWish, FilePiece, GivenFile,
};
pub use pasted::{
    FoundKey, KeptKey, LONGEST_KEY, is_key_name, kept_keys_in, key_in, keys_in, with_key_names,
};
pub use profiles::{BrowserProfile, Cookies};
pub use pulls::*;
pub use queue::{MergeQueue, QueueAct, QueueStep, QueueStop, QueuedPull};
pub use quotes::{
    LONGEST_COMMENT, LONGEST_QUOTE, Quote, beside_quotes, cited_quotes, quotes_in, told_quotes,
    without_quotes,
};
pub use repos::{MergeWay, OwnRepos, Repos};
pub use secrets::{SecretReference, SecretStore, SecretStoreChange};
pub use senders::{Sender, from_agent, from_crucible, question_from, sender_of, task_from, without_sender};
pub use terminal::TerminalData;
pub use trees::{Clearing, Keep, OwnClearing, OwnTrees, Submodules, Trees};
pub use wishes::{MOST_FIELDS, SecretEnd, SecretField, SecretWish, ended_secret, secret_ended};
pub use writing::{Naming, OwnWriting, Style, Writers, Writing, WritingNow};
