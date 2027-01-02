//! The tool that loads skills, and what a model knows about them before.
use crate::{Collection, Options, library, library::Library, skill};
use phenix_agent::{
    UserPrompt, conversation::Conversation, model::context::Skill as Instructions, tools::Tool,
};
use phenix_graph::{ContractValue, ValidatedResourceSet};
use phenix_kernel::CallbackError;
use phenix_plugin::PluginSet;
use phenix_provider_json::{Codec, with_codecs};
use phenix_sessions::{Context, Event, Listener, Message, Origin, Parts, Service, SessionPlugin};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
};

const SKILL: &str = "skill";

const HOW: &str = "\
Skills are instructions for particular kinds of work. Use them without being asked: \
before you start work that one of these fits, load it with the tool `skill` and follow it. \
When a line of the user's message begins with `/` and the name of a skill, load that \
skill first; what follows the name is its input. If you still follow a skill whose text \
is no longer in the conversation, load it again.

Skills may name tools of other programs. \"The Skill tool\" is `skill`. A sub-agent with a \
fresh context is an agent that you start, if you have the tools for it; otherwise do its \
part yourself.

";

const PROPOSE: &str = "
These lead the user through longer work, so the user decides. When one fits, propose it \
in one line, and load it once the user agrees or names it:

";

#[derive(ContractValue, Serialize, Deserialize)]
#[contract(schema = "agent.skill.load")]
struct Load {
    #[serde(default)]
    name: String,
    #[serde(default)]
    file: String,
}

/// By session, the skills that the user started in it.
type Started = Arc<Mutex<BTreeMap<String, BTreeSet<String>>>>;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Clone)]
struct Shelf {
    options: Options,
    collections: Arc<OnceLock<Vec<Collection>>>,
    started: Started,
}

impl Shelf {
    /// Read again each time, so that a changed skill works at once.
    fn library(&self) -> Result<Library, String> {
        let collections = self.collections.get().map_or(&[][..], Vec::as_slice);
        Library::of(collections, &self.options.user)
    }

    fn note(&self, session: &str, messages: &[Message]) {
        let user = messages.iter().filter(|m| m.origin == Origin::User);
        let names = user.flat_map(|message| skill::started(&message.prompt.text));
        let mut started = lock(&self.started);
        let started = started.entry(session.into()).or_default();
        started.extend(names.map(str::to_owned));
    }

    fn named(&self, session: &str, skill: &str) -> bool {
        let started = lock(&self.started);
        started.get(session).is_some_and(|s| s.contains(skill))
    }

    fn load(&self, session: &Session, Load { name, file }: &Load) -> Result<String, String> {
        let library = self.library()?;
        let skill = library.find(name)?;
        if skill.only_user && !session.chat && !self.named(&session.id, name) {
            return Err(format!("only the user can start {name:?}"));
        }
        match &**file {
            "" => skill.load(),
            file => skill.file(file),
        }
    }
}

#[derive(Clone)]
struct Session {
    id: String,
    /// The user opened it, and no other session.
    chat: bool,
}

impl Listener for Shelf {
    fn event(&self, session: &str, event: &Event) {
        if let Event::Started(messages) = event {
            self.note(session, messages);
        }
    }
}

pub struct Skills(Shelf);

impl Skills {
    pub fn new(options: Options) -> Self {
        Self(Shelf {
            options,
            collections: Arc::default(),
            started: Arc::default(),
        })
    }
}

/// What the user wrote in earlier turns, for a chat that is opened again.
fn messages(history: &Conversation) -> Vec<Message> {
    let Ok(history) = history.read_history() else {
        return Vec::new();
    };
    let turns = history.turns.into_iter().zip(history.parts);
    turns
        .flat_map(|(turn, parts)| {
            let prompt = UserPrompt {
                text: turn.prompt,
                images: turn.images,
            };
            Message::split(prompt, &parts)
        })
        .collect()
}

impl SessionPlugin for Skills {
    fn loaded(&self, plugins: &PluginSet) {
        let _ = self.0.collections.set(library::collections(plugins));
    }

    fn start(&self, service: &Service) -> Result<(), CallbackError> {
        service.listen(Arc::new(self.0.clone()));
        Ok(())
    }

    fn extend(&self, context: &Context, mut parts: Parts) -> Result<Parts, CallbackError> {
        let info = context.session;
        let session = Session {
            id: info.id.clone(),
            chat: info.parent.is_none(),
        };
        let kind = info.kind.as_ref();
        if !session.chat && !kind.is_some_and(|kind| self.0.options.kinds.contains(kind)) {
            return Ok(parts);
        }
        self.0.note(&session.id, &messages(context.history));
        let library = self.0.library()?;
        let mut instructions = format!("{HOW}{}", library.automatic());
        if session.chat {
            instructions.push_str(PROPOSE);
            instructions.push_str(&library.of_user());
        }
        parts.skills.push(Instructions {
            id: "skills".into(),
            description: "Which skills there are".into(),
            instructions,
        });
        let (shelf, service) = (self.0.clone(), context.service.clone());
        let tool = Tool::new(SKILL, move |mut load: Load| {
            load.name = load.name.trim().trim_start_matches('/').to_owned();
            let loaded = shelf.load(&session, &load);
            // The model may write anything as a name, and the log has no messages.
            let known = shelf
                .library()
                .is_ok_and(|all| all.find(&load.name).is_ok());
            let name = known.then_some(&load.name);
            let file = loaded.is_ok().then_some(&load.file);
            service.record(&json!({
                "type": "skill", "session": session.id, "skill": name, "file": file,
                "named_by_user": shelf.named(&session.id, &load.name),
                "loaded": loaded.is_ok(),
            }));
            loaded
        })
        .description("Load the instructions of a skill, or one of its files.");
        let codec = Codec::serde::<Load>(json!({
            "type": "object", "required": ["name"], "additionalProperties": false,
            "properties": {
                "name": {"type": "string", "description": "Name of the skill"},
                "file": {
                    "type": "string",
                    "description": "A file that the instructions of the skill name",
                },
            },
        }));
        let none = ValidatedResourceSet::try_new(Vec::new())?;
        parts.tools = parts.tools.with_plugin(
            "phenix-skills.skill",
            with_codecs(tool, [codec]),
            BTreeMap::from([(SKILL.to_owned(), none)]),
        );
        Ok(parts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Files;

    const FREE: Files = &[(
        "SKILL.md",
        "---\nname: free\ndescription: Use it\n---\nDo it.",
    )];
    const OWN: Files = &[
        (
            "SKILL.md",
            "---\nname: own\ndescription: Mine\ndisable-model-invocation: true\n---\nAsk.",
        ),
        ("more.md", "more"),
    ];

    fn shelf() -> Shelf {
        let options = Options {
            user: Vec::new(),
            kinds: BTreeSet::new(),
        };
        let skills = Skills::new(options);
        let collection = Collection::embedded("test", &[("free", FREE), ("own", OWN)]);
        assert!(skills.0.collections.set(vec![collection]).is_ok());
        skills.0
    }

    fn load(shelf: &Shelf, id: &str, name: &str, file: &str) -> Result<String, String> {
        let (name, file) = (name.into(), file.into());
        let session = Session {
            id: id.into(),
            chat: id == "chat",
        };
        shelf.load(&session, &Load { name, file })
    }

    #[test]
    fn an_agent_starts_a_skill_of_the_user_only_if_the_user_wrote_that() {
        let shelf = shelf();
        assert_eq!(load(&shelf, "s", "free", "").unwrap(), "Do it.");
        assert!(load(&shelf, "s", "own", "").is_err());
        // A chat may after a yes, which the program cannot recognize.
        assert!(load(&shelf, "chat", "own", "").is_ok());
        shelf.note("s", &[Message::from_session("t", "agent", "/own")]);
        shelf.note("s", &[Message::user("see /own and a/own\n/owner")]);
        assert!(load(&shelf, "s", "own", "").is_err());
        shelf.note("s", &[Message::user("Hello\n/own this plan")]);
        assert!(load(&shelf, "s", "own", "").unwrap().starts_with("Ask."));
        assert_eq!(load(&shelf, "s", "own", "more.md").unwrap(), "more");
        assert!(load(&shelf, "other", "own", "").is_err());
    }
}
