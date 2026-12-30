//! The commands a person types: init, moves, handoff, retro, config, update, help.

use std::collections::BTreeMap;
use std::io::{BufRead, IsTerminal, Read, Write};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::clock::{iso, minute, now_ms};
use crate::consts::{
    DECISIONS, MARKER, NOTES, ORACLE, REWORK, SCRATCH, SCRATCH_DAYS, SETTINGS, home_dir,
};
use crate::git::{git, root_of, worktrees};
use crate::journal::{Journal, since_handoff};
use crate::notes::{notes_of, place_of};
use crate::paths::{native, resolve, within};
use crate::rework::{CLASSES, OUTCOMES, check_rework};
use crate::scaffold::{described, scaffold};
use crate::session::{listed_values, reading_note, stream_note};
use crate::settings::{
    defaults, directives_of, get_str, oracle_of, read_json, settings_for, user_settings,
};
use crate::snapshot::{Snapshot, check_handoff, snapshot};
use crate::streams;
use crate::update::update;
use crate::wizard::walk;

const SUMMARY: &str = "heeded: good habits, installed rather than remembered

Usage: heeded <command> [dir] [options]

  init     stamp a repo
  moves    what changed since the last handoff
  handoff  write this checkout's handoff
  streams  the lines of work under way, one per worktree
  stream   start a stream in a worktree, land it, or close it unmerged;
           or make a session read only, with no worktree at all
  decision start the next decision record
  retro    log how a finished task turned out
  config   step through your settings, global or for this repo
  update   install the latest release and update the plugin
  version  which build this is
  help     this, or more about one command (heeded help config)

[dir] defaults to the current folder; any folder in a repo means
that repo, and in a worktree of it, that worktree.";

fn help_for(topic: &str) -> Option<String> {
    let user_file = home_dir().join(SETTINGS);

    Some(match topic {
        "init" => format!(
            "heeded init [dir] [--notes <folder>] [--private <folder>] [--tracked]

  Stamps a repo so heeded's hooks gate it. Writes {MARKER} at the root,
  the notes folder it names (default {NOTES}) with handoff.md, plan.md,
  decisions/ and rework.jsonl, and a package.json with a failing check
  script if the repo has none and checks.oracle is npm run check.
  Never overwrites. A marker from an older heeded gains an about line
  that says what heeded is and where it comes from, and keeps the rest.

  What it creates is hidden from this clone's git (.git/info/exclude)
  unless --tracked. --notes puts the notes somewhere else, such as a
  private checkout inside the repo.

  --private keeps the handoff and journal in a folder of their own that
  git never sees, while the plan, decisions and rework log stay in the
  notes, so they can be tracked and the rest never is. A new private
  folder ignores itself; a commit carrying anything from it is refused."
        ),
        "moves" => "heeded moves [dir]

  Prints the time, where the handoff is, and every move the hooks
  logged since the handoff was last written. In a linked worktree
  that is the stream's own handoff. In the main checkout it also
  lists the streams that are done with and still to be folded in."
            .to_string(),
        "handoff" => "heeded handoff [--from <file>]

  Writes the handoff of the checkout you are in, whole, from a file or
  from stdin. It is the file heeded moves names: the stream's own in a
  linked worktree, the project's in the main checkout. It works where
  an editor's own tools are kept out of the main checkout, which holds
  a stream's handoff when the notes are hidden or private.

  Refuses text without the fixed shape, or that is what the handoff
  already says, and then leaves the file as it was. The shape is a
  # Handoff title, a Last session: line, and the sections Did,
  Did not, Open and Next."
            .to_string(),
        "streams" => "heeded streams [dir] [--drop <name>]

  Lists the lines of work under way in a repo. The main checkout
  keeps the project's handoff. Every linked worktree a session starts
  in is a stream, named for its branch, with a handoff and journal of
  its own. For each: its branch and folder, its handoff, the moves
  since, and the files it changed that the main checkout does not
  have. Then the files changed in more than one place, and the
  scratch folders read-only sessions have left.

  --drop removes a stream once its branch is merged into the main
  checkout's or is gone: its worktree and its branch, where git agrees
  they hold nothing more, then its folder. Carry what its handoff
  leaves open into the project's handoff first."
            .to_string(),
        "stream" => format!(
            "heeded stream start <branch> [--from <ref>]
heeded stream land [name]
heeded stream close [name] [--discard]
heeded stream read [name]
heeded stream write

  The ends of a stream's life, for a session to run, and the lighter
  thing for a session that is only there to look.

  start makes a worktree on <branch> under the main checkout, or finds
  the one the branch has. A branch that is new here starts at --from,
  else at the one remote branch of that name (fetch it first, to look
  at someone else's work), else where the main checkout stands. The
  folder is streams.worktrees if you set it, .claude/worktrees when
  Claude Code runs the command, and .worktrees otherwise; heeded hides
  it from this clone's git. It writes the
  stream's blank handoff and says what a session in it is told. A
  session that then moves into the worktree is that stream's from its
  next move, whatever checkout it started in.

  land brings a finished stream's branch into the main checkout's, by
  fast forward only. It refuses while the stream has work not
  committed, moves since its handoff, or a main branch that has moved
  on: merge that in from the worktree first. Run it in the stream's
  worktree, or from the main checkout with the stream's name. It goes
  by permission.commit. A session that ran it in the worktree and then
  returns to the main checkout is the project's again, and owes the
  project's handoff for the landing.

  close ends a stream that is not going to be merged: a review, a
  trial, something given up. It refuses while closing would lose
  anything: work not committed, commits on no other branch or remote
  here, or moves nobody handed off. --discard says the owner has let
  that go, and always needs their OK. From the main checkout, with the
  stream's name, it clears the stream away. In the stream's worktree it
  marks it, and heeded streams --drop finishes once the session has
  left. A stream nobody handed off in leaves the project nothing to
  record.

  read makes the session that runs it read only in the checkout it is
  in, for questions, a look around, a review of what is checked out.
  No worktree, no branch, no handoff: it owes nothing so long as it
  leaves the checkout as it found it. What it writes goes in a scratch
  folder of its own, [name] or the time, under streams.scratch
  ({SCRATCH} unless you set it), which ignores itself; scratch not
  written to for {SCRATCH_DAYS} days is thrown away by the next read. An
  edit anywhere else in the repo is refused before it is made, and so
  is a commit. A change one of its commands makes is asked for at
  stop: put it back, or switch. What changes at any other time is
  taken for yours. Beside a session that is writing in the same
  checkout the two do not get in each other's way.

  write switches a read-only session back, in the same checkout: from
  its next move it owes that checkout's handoff as any session does,
  also for what it changed while read only. start does the same and
  gives it a worktree of its own, which is the one to take while
  another session is writing here."
        ),
        "decision" => "heeded decision <title> [--from <file>]

  Starts the next decision record in the notes of the repo you are
  in: decisions/NNNN-kebab-title.md, dated, in the fixed shape. The
  number is one past the highest in any branch, remote branch or
  worktree, so that two lines of work never take the same one.

  --from takes what goes under the Status line from a file: the
  sections Context, Decision and Consequences, and any lines before
  them. Without it they are left blank to fill in."
            .to_string(),
        "retro" => format!(
            "heeded retro [dir] --task <text> --outcome <outcome> --class <class>
             [--note <text>]

  Logs how a finished task turned out, one line in rework.jsonl.
    outcome  {}
    class    {}
  The class is none when, and only when, the outcome is kept.",
            OUTCOMES.join(", "),
            CLASSES.join(", ")
        ),
        "config" => format!(
            "heeded config [dir] [--global | --local | --show]

  Steps through every setting and asks for each, then writes the file.
  Enter keeps what is there.
    --global  your own config, {}
    --local   this repo's {MARKER}, over yours; inherit drops a value
              so yours applies
    --show    change nothing; write your config if it is missing, and
              print what is in effect here
  With none of them, it asks which file, or shows when nobody is at
  the keyboard.",
            user_file.display()
        ),
        "update" => "heeded update [--check]

  Installs the latest release in place of this build when it is newer:
  downloads the binary for this machine, checks it against the
  release's SHA256SUMS and that it runs, swaps it in, then updates the
  Claude Code plugin. --check says what it would do and does nothing.
  Needs curl."
            .to_string(),
        "help" => "heeded help [command]

  Prints this, or more about one command."
            .to_string(),
        _ => return None,
    })
}

/// Parsed arguments: positionals in order, and flags by name.
#[derive(Default, Debug)]
pub struct Args {
    pub positionals: Vec<String>,
    pub values: BTreeMap<String, String>,
    pub flags: Vec<String>,
}

const VALUED: [&str; 8] = [
    "notes", "private", "task", "outcome", "class", "note", "drop", "from",
];
const SWITCHES: [&str; 8] = [
    "tracked", "global", "local", "show", "help", "version", "check", "discard",
];

pub fn parse(argv: &[String]) -> Result<Args, String> {
    let mut args = Args::default();
    let mut rest = argv.iter();

    while let Some(arg) = rest.next() {
        if arg == "-h" {
            args.flags.push("help".into());
            continue;
        }
        let Some(flag) = arg.strip_prefix("--") else {
            args.positionals.push(arg.clone());
            continue;
        };
        let (name, inline) = match flag.split_once('=') {
            Some((name, value)) => (name, Some(value.to_string())),
            None => (flag, None),
        };

        if VALUED.contains(&name) {
            let value = inline.or_else(|| rest.next().cloned());
            let value =
                value.ok_or_else(|| format!("Option '--{name} <value>' argument missing"))?;
            args.values.insert(name.to_string(), value);
        } else if SWITCHES.contains(&name) && inline.is_none() {
            args.flags.push(name.to_string());
        } else {
            return Err(format!("Unknown option '--{name}'"));
        }
    }

    Ok(args)
}

impl Args {
    fn has(&self, flag: &str) -> bool {
        self.flags.iter().any(|own| own == flag)
    }

    fn value(&self, name: &str) -> Option<&str> {
        self.values.get(name).map(String::as_str)
    }
}

// the checkout at `root` as the gate sees it, or why it is not gated
fn stamped(root: &Path) -> Result<Snapshot, String> {
    let now = snapshot(root, None)?;

    if now.notes.is_some() {
        Ok(now)
    } else {
        Err(format!(
            "{} has no {MARKER}. Stamp it with: heeded init",
            root.display()
        ))
    }
}

fn init(root: &Path, args: &Args) -> Result<(), String> {
    let npm = oracle_of(&settings_for(root, &home_dir())) == ORACLE;
    let done = scaffold(
        root,
        args.value("notes"),
        args.value("private"),
        args.has("tracked"),
        npm,
    )?;

    println!("{}", root.display());
    for (file, did) in &done.files {
        println!("  {did:<8}{file}");
    }
    if !done.check {
        println!("package.json has no \"check\" script. Add one.");
    }

    Ok(())
}

fn moves(root: &Path) -> Result<(), String> {
    let now = stamped(root)?;
    let all = Journal::new(now.journal.as_ref().map(PathBuf::from)).read();
    let left = since_handoff(&all);

    println!("Now: {}", minute(now_ms()));
    if let Some(stream) = &now.stream {
        println!("Stream: {stream}");
    }
    println!("Handoff: {}", now.file.as_deref().unwrap_or_default());
    if left.is_empty() {
        println!("No moves since it was last written.");
    } else {
        println!("Moves since it was last written:\n{}", listed_values(left));
    }

    // the main checkout takes in what a finished stream left open
    let main = now.main.as_deref().map(Path::new);
    let done = match main.filter(|_| now.stream.is_none()) {
        Some(main) => streams::landed(main, &streams::streams_of(main)),
        None => vec![],
    };
    if !done.is_empty() {
        println!("Streams done with, to fold into this handoff:");
        for line in done {
            println!("- {line}");
        }
    }

    Ok(())
}

fn text_of(data: Vec<u8>, whence: &str) -> Result<String, String> {
    let text = String::from_utf8(data)
        .map_err(|_| format!("{whence} is not UTF-8 text. Save it as UTF-8."))?;

    Ok(text.strip_prefix('\u{feff}').unwrap_or(&text).to_string())
}

fn text_from(file: &str) -> Result<String, String> {
    let here = std::env::current_dir().unwrap_or_default();
    let file = resolve(&here, &native(file));
    let shown = file.display().to_string();
    let data = std::fs::read(&file).map_err(|ex| format!("{shown}: {ex}"))?;

    text_of(data, &shown)
}

// nobody types a handoff at a prompt, so a keyboard gets the help
fn text_piped() -> Result<String, String> {
    let mut stdin = std::io::stdin();
    if stdin.is_terminal() {
        return Err(help_for("handoff").unwrap_or_default());
    }

    let mut data = Vec::new();
    stdin
        .read_to_end(&mut data)
        .map_err(|ex| format!("stdin: {ex}"))?;

    text_of(data, "stdin")
}

fn missing_from(text: &str) -> Vec<&'static str> {
    check_handoff(text)
        .into_iter()
        .map(|problem| match problem {
            "title" => "`# Handoff` as its first line",
            "last-session" => "a `Last session: ` line that says when and who",
            _ => "`## Did`, `## Did not`, `## Open` and `## Next`, in that order, as its only `##` sections",
        })
        .collect()
}

// the one way to write a handoff that no harness's rules on which files
// its edit tools may touch can bar. It says where to no one: the file is
// this checkout's own, so a stream cannot write the project's with it
fn handoff(root: &Path, args: &Args) -> Result<(), String> {
    if args.positionals.len() > 1 {
        return Err(help_for("handoff").unwrap_or_default());
    }
    let now = stamped(root)?;
    let file = PathBuf::from(now.file.as_deref().unwrap_or_default());
    let text = match args.value("from") {
        Some(from) => text_from(from)?,
        None => text_piped()?,
    };
    let kept = |why: String| format!("Not written, {} is as it was. {why}", file.display());

    let missing = missing_from(&text);
    if !missing.is_empty() {
        return Err(kept(format!("The text needs {}.", missing.join("; "))));
    }
    // the gate goes by the file changing
    if std::fs::read_to_string(&file).is_ok_and(|old| old == text) {
        return Err(kept(
            "It already says exactly that. To hand off again, bring it up to date, \
its `Last session:` time included."
                .to_string(),
        ));
    }

    // a stream no session has started in has no folder yet
    if let Some(stream) = &now.stream {
        streams::open(&file, stream, now.branch.as_deref(), now.head.as_deref());
    }
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|ex| format!("{}: {ex}", dir.display()))?;
    }
    std::fs::write(&file, text).map_err(|ex| format!("{}: {ex}", file.display()))?;
    println!("wrote {}", file.display());

    Ok(())
}

fn main_of(root: &Path) -> Result<PathBuf, String> {
    let now = stamped(root)?;

    Ok(now.main.map_or_else(|| root.to_path_buf(), PathBuf::from))
}

fn board(root: &Path, args: &Args) -> Result<(), String> {
    let main = main_of(root)?;

    if let Some(name) = args.value("drop") {
        for gone in streams::drop(&main, name, root)? {
            println!("removed {gone}");
        }
        return Ok(());
    }

    let now = stamped(&main)?;
    println!("Now: {}", minute(now_ms()));
    println!("Main checkout: {}", main.display());
    println!("  Handoff: {}", now.file.as_deref().unwrap_or_default());
    println!("{}", streams::board(&main));

    let scratch = streams::scratch_board(&main, &scratch_in(&main)?);
    if !scratch.is_empty() {
        println!(
            "Scratch from read-only sessions, thrown away once {SCRATCH_DAYS} days unwritten:"
        );
        for line in scratch {
            println!("{line}");
        }
    }

    Ok(())
}

// the folder scratch goes under in the checkout at `root`, by the
// settings of the marker in force there
fn scratch_in(root: &Path) -> Result<String, String> {
    let held = stamped(root)?
        .stamp
        .map_or_else(|| root.to_path_buf(), PathBuf::from);
    let said = settings_for(&held, &home_dir());

    Ok(streams::scratch_folder(get_str(
        &said, "streams", "scratch",
    )))
}

// `heeded stream start <branch>` and `heeded stream land [name]`: the two
// ends of a stream's life, for a session that sets one up or finishes it
fn stream(root: &Path, args: &Args) -> Result<(), String> {
    let main = main_of(root)?;
    let word = |at: usize| args.positionals.get(at).map(String::as_str);

    match (word(1), word(2)) {
        (Some("start"), Some(branch)) => {
            let held = stamped(root)?
                .stamp
                .map_or_else(|| main.clone(), PathBuf::from);
            let said = settings_for(&held, &home_dir());
            let claude = std::env::var_os("CLAUDECODE").is_some_and(|set| !set.is_empty());
            let folder = streams::worktrees_folder(get_str(&said, "streams", "worktrees"), claude);
            let tree = streams::start(&main, branch, &folder, args.value("from"))?;
            // a read-only session that asked for this is to write
            streams::write(root);
            let now = stamped(&tree)?;
            let stamp = now.stamp.as_deref().unwrap_or(&now.root);
            let settings = settings_for(Path::new(stamp), &home_dir());
            let fresh = now
                .file
                .as_deref()
                .is_some_and(|file| streams::untouched(Path::new(file)));

            println!("Worktree: {}", tree.display());
            println!("{}", stream_note(&now, fresh, oracle_of(&settings)));
            println!(
                "Next: move this session into the worktree. With an EnterWorktree tool, give \
it that path. With none, work there directly: run each command with that folder as its \
working directory, and read and edit files by their paths inside it. From its next move \
there this is the stream's session, and it is that handoff it cannot stop without. Then \
start on the task."
            );
            Ok(())
        }
        (Some("land"), name) => {
            let done = streams::land(&main, root, name)?;
            let leave = if done.inside {
                format!(
                    "\n- Leave the worktree: the ExitWorktree tool with action \"keep\" if you \
have it; if not, do what follows from {}.",
                    main.display()
                )
            } else {
                String::new()
            };

            println!(
                "Landed: {} is in {} in {}.\nNext, in this order:{leave}\n\
- Write the project's handoff with the heeded:handoff skill. `heeded moves` names this \
stream's handoff: carry over what it leaves open.\n\
- `heeded streams --drop {}` removes the stream's worktree, its branch and its folder.",
                done.branch,
                done.onto,
                main.display(),
                done.name
            );
            Ok(())
        }
        (Some("close"), name) => {
            let done = streams::close(&main, root, name, args.has("discard"))?;

            println!("Closed: stream {} will not be merged.", done.name);
            for gone in &done.removed {
                println!("removed {gone}");
            }
            let carry = if done.carries {
                "\n- Write the project's handoff with the heeded:handoff skill. `heeded moves` \
names this stream's handoff: carry over what it leaves open."
            } else {
                ""
            };
            if done.inside {
                println!(
                    "Next, in this order:\n- Leave the worktree: the ExitWorktree tool with \
action \"keep\" if you have it; if not, do what follows from {}.{carry}\n- `heeded streams \
--drop {}` removes the stream's worktree, its branch and its folder.",
                    main.display(),
                    done.name
                );
            } else if done.carries {
                println!(
                    "Next, in this order:{carry}\n- `heeded streams --drop {}` removes the \
stream's folder.",
                    done.name
                );
            }
            Ok(())
        }
        (Some("read"), name) if word(3).is_none() => {
            let done = streams::read(root, &scratch_in(root)?, name)?;
            let scratch = done.scratch.display().to_string();

            println!("Read only: this session, in {}.", root.display());
            println!("Scratch: {scratch}");
            for gone in &done.swept {
                println!("removed {gone}, not written to for {SCRATCH_DAYS} days");
            }
            println!("{}", reading_note(&scratch));
            Ok(())
        }
        (Some("write"), None) => {
            let now = stamped(root)?;
            if !streams::write(root) {
                return Err(format!(
                    "{} is not a checkout heeded can leave a note in: it has no git folder \
of its own.",
                    root.display()
                ));
            }

            println!(
                "Write: a read-only session that ran this writes in {} again from its next \
move. It owes {} for what it changes from here on, and for anything it changed while read \
only and did not put back. A session that was not read only is as it was.\nIf another \
session is writing in this checkout, take a worktree instead: heeded stream start <branch>.",
                root.display(),
                now.file.as_deref().unwrap_or("the handoff")
            );
            Ok(())
        }
        _ => Err(help_for("stream").unwrap_or_default()),
    }
}

// decision

fn number_of(name: &str) -> Option<u32> {
    let digits: String = name.chars().take_while(char::is_ascii_digit).collect();

    name[digits.len()..]
        .starts_with('-')
        .then(|| digits.parse().ok())
        .flatten()
}

fn on_disk(decisions: &Path) -> Vec<String> {
    std::fs::read_dir(decisions)
        .map(|found| {
            found
                .flatten()
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default()
}

// record names in every branch and remote branch, for notes git tracks
fn in_refs(root: &Path, decisions: &Path) -> Vec<String> {
    let at = within(root, decisions);
    if at.starts_with("..") || Path::new(&at).is_absolute() {
        return vec![];
    }

    let refs = git(
        root,
        &[
            "for-each-ref",
            "--format=%(objectname)",
            "refs/heads",
            "refs/remotes",
        ],
    )
    .unwrap_or_default();
    let mut tips: Vec<&str> = refs.lines().collect();
    tips.sort_unstable();
    tips.dedup();

    tips.iter()
        .filter_map(|tip| git(root, &["ls-tree", "--name-only", tip, &format!("{at}/")]))
        .flat_map(|listed| {
            listed
                .lines()
                .filter_map(|file| file.rsplit('/').next().map(str::to_string))
                .collect::<Vec<_>>()
        })
        .collect()
}

fn kebab(title: &str) -> String {
    let words: Vec<String> = title
        .to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_string)
        .collect();

    words.join("-")
}

const RECORD: [&str; 3] = ["## Context", "## Decision", "## Consequences"];

// what goes under a record's Status line
fn body_from(file: &str) -> Result<String, String> {
    let text = text_from(file)?.replace("\r\n", "\n");
    let missing: Vec<&str> = RECORD
        .into_iter()
        .filter(|head| !text.lines().any(|line| line.trim_end() == *head))
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "No record made. {file} needs these sections: {}.",
            missing.join(", ")
        ));
    }
    let text = text.trim();
    let gap = if text.starts_with('#') { "\n" } else { "" };

    Ok(format!("{gap}{text}\n"))
}

fn decision(root: &Path, title: &str, from: Option<&str>) -> Result<(), String> {
    let now = stamped(root)?;
    let name = kebab(title);
    if name.is_empty() {
        return Err(help_for("decision").unwrap_or_default());
    }
    let body = match from {
        Some(file) => body_from(file)?,
        None => format!("\n{}\n", RECORD.join("\n\n")),
    };

    let decisions = PathBuf::from(now.notes.unwrap_or_default()).join(DECISIONS);
    // every checkout's folder, for records not committed yet
    let elsewhere = worktrees(root).into_iter().filter_map(|tree| {
        let main = now.main.as_deref().map(Path::new);
        let place = place_of(&tree.root, main, tree.branch.as_deref()).ok()?;

        Some(place.notes?.join(DECISIONS))
    });
    let taken = on_disk(&decisions)
        .into_iter()
        .chain(elsewhere.flat_map(|folder| on_disk(&folder)))
        .chain(in_refs(root, &decisions))
        .filter_map(|name| number_of(&name))
        .max()
        .unwrap_or(0);
    std::fs::create_dir_all(&decisions).map_err(|ex| format!("{}: {ex}", decisions.display()))?;

    // another line of work may take a number first: the next free one
    for number in taken + 1..taken + 100 {
        let file = decisions.join(format!("{number:04}-{name}.md"));
        let text = format!(
            "# {number:04}: {}\n\nDate: {}\nStatus: accepted\n{body}",
            title.trim(),
            minute(now_ms())
        );
        let opened = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&file);

        match opened {
            Ok(mut out) => {
                out.write_all(text.as_bytes())
                    .map_err(|ex| format!("{}: {ex}", file.display()))?;
                println!("created {}", file.display());
                return Ok(());
            }
            Err(ex) if ex.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(ex) => return Err(format!("{}: {ex}", file.display())),
        }
    }

    Err(format!("No free number in {}", decisions.display()))
}

fn retro(root: &Path, args: &Args) -> Result<(), String> {
    let notes = PathBuf::from(stamped(root)?.notes.unwrap_or_default());
    let (task, outcome, class) = (
        args.value("task").unwrap_or(""),
        args.value("outcome").unwrap_or(""),
        args.value("class").unwrap_or(""),
    );
    let problems = check_rework(task, outcome, class);

    if !problems.is_empty() {
        let help = help_for("retro").unwrap_or_default();
        return Err(format!(
            "Not logged, bad {}.\n\n{help}",
            problems.join(", ")
        ));
    }

    let file = notes.join(REWORK);
    let entry = json!({
        "ts": iso(now_ms()),
        "task": task,
        "outcome": outcome,
        "failureClass": class,
        "note": args.value("note").unwrap_or("")
    });
    Journal::new(Some(file.clone())).append(&entry);
    println!("Logged to {}", file.display());

    Ok(())
}

// config

fn seeded(root: &Path) -> Value {
    let global = |key: &str| {
        git(root, &["config", "--global", key])
            .unwrap_or_default()
            .trim()
            .to_string()
    };
    let mut config = defaults();
    config["identity"]["name"] = json!(global("user.name"));
    config["identity"]["email"] = json!(global("user.email"));

    config
}

fn write_json(file: &Path, data: &Value) -> Result<(), String> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|ex| format!("{}: {ex}", dir.display()))?;
    }
    let text = serde_json::to_string_pretty(data).unwrap_or_default();

    std::fs::write(file, format!("{text}\n")).map_err(|ex| format!("{}: {ex}", file.display()))
}

fn in_effect(root: &Path) {
    let mut settings = settings_for(root, &home_dir());
    let directives: Vec<String> = directives_of(&settings)
        .iter()
        .map(|(name, said)| format!("{name} ({} characters)", said.chars().count()))
        .collect();
    settings["directives"] = json!(directives);

    println!("In effect in {}:", root.display());
    println!(
        "{}",
        serde_json::to_string_pretty(&settings).unwrap_or_default()
    );
}

fn show(root: &Path) -> Result<(), String> {
    let file = home_dir().join(SETTINGS);
    let missing = !file.exists();
    if missing {
        write_json(&file, &seeded(root))?;
    }

    println!(
        "{} {}",
        if missing { "created" } else { "kept" },
        file.display()
    );
    in_effect(root);

    Ok(())
}

// a person gets a prompt; piped answers are read up front, one per line
fn asker() -> Box<dyn FnMut(&str) -> String> {
    if std::io::stdin().is_terminal() {
        return Box::new(|question: &str| {
            print!("{question}");
            let _ = std::io::stdout().flush();
            let mut line = String::new();
            let _ = std::io::stdin().lock().read_line(&mut line);
            line.trim_end_matches(['\r', '\n']).to_string()
        });
    }

    let mut text = String::new();
    let _ = std::io::stdin().read_to_string(&mut text);
    let mut lines: Vec<String> = text
        .split('\n')
        .map(|line| line.trim_end_matches('\r').to_string())
        .collect();
    lines.reverse();

    Box::new(move |question: &str| {
        let answer = lines.pop().unwrap_or_default();
        println!("{question}{answer}");
        answer
    })
}

fn config(root: &Path, args: &Args) -> Result<(), String> {
    // a worktree with no marker of its own is under the main checkout's
    let held = snapshot(root, None).ok().and_then(|now| now.stamp);
    let root = held.as_deref().map_or(root, Path::new);
    let (global, local) = (args.has("global"), args.has("local"));
    if args.has("show") || (!global && !local && !std::io::stdin().is_terminal()) {
        return show(root);
    }

    let mut ask = asker();
    let mut say = |text: &str| println!("{text}");
    let user_file = home_dir().join(SETTINGS);
    let mut scope_local = local;

    if !local && !global && notes_of(root)?.is_some() {
        let answer = ask(&format!(
            "Edit [g]lobal ({}) or [l]ocal ({MARKER} here)? ",
            user_file.display()
        ));
        scope_local = answer.trim().to_lowercase().starts_with('l');
    }

    let (file, start, inherited) = if scope_local {
        stamped(root)?;
        let file = root.join(MARKER);
        let start = read_json(&file);
        (file, start, user_settings(&home_dir()))
    } else {
        let start = if user_file.exists() {
            read_json(&user_file)
        } else {
            seeded(root)
        };
        (user_file, start, defaults())
    };

    say(&format!(
        "Editing {}. Enter keeps what is there.",
        file.display()
    ));
    let next = walk(start, &mut *ask, &mut say, scope_local, &inherited);
    // a marker says what heeded is; the user's own config has no need to
    let next = if scope_local { described(next) } else { next };
    write_json(&file, &next)?;
    say(&format!("wrote {}", file.display()));
    in_effect(root);

    Ok(())
}

/// Runs a command line. `Err` is what to tell the person, who gets exit 1.
pub fn run(argv: &[String]) -> Result<(), String> {
    let args = parse(argv)?;
    let name = args.positionals.first().map(String::as_str);
    let arg = args.positionals.get(1).map(String::as_str);
    let unknown = |name: &str| format!("No command \"{name}\".\n\n{SUMMARY}");

    if name == Some("version") || args.has("version") {
        println!("heeded {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }

    let topic = match (name, args.has("help")) {
        (None, _) => Some(None),
        (Some(name), true) => Some(Some(name)),
        (Some("help"), false) => Some(arg),
        _ => None,
    };
    if let Some(topic) = topic {
        let text = match topic {
            Some(topic) => help_for(topic).ok_or_else(|| unknown(topic))?,
            None => SUMMARY.to_string(),
        };
        println!("{text}");
        return Ok(());
    }

    let name = name.unwrap_or_default();
    if name == "update" {
        return update(args.has("check"));
    }
    if !matches!(
        name,
        "init" | "moves" | "handoff" | "streams" | "stream" | "decision" | "retro" | "config"
    ) {
        return Err(unknown(name));
    }
    if args.has("global") && args.has("local") {
        return Err("Pick one of --global and --local.".to_string());
    }

    let here = std::env::current_dir().unwrap_or_default();
    // a decision's argument is its title, a stream's is what to do, and a
    // handoff takes none: all are about the checkout you are in
    let dir = if matches!(name, "decision" | "stream" | "handoff") {
        None
    } else {
        arg
    };
    let root = root_of(&resolve(&here, dir.unwrap_or(".")));

    match name {
        "init" => init(&root, &args),
        "moves" => moves(&root),
        "handoff" => handoff(&root, &args),
        "streams" => board(&root, &args),
        "stream" => stream(&root, &args),
        "decision" => decision(&root, arg.unwrap_or_default(), args.value("from")),
        "retro" => retro(&root, &args),
        _ => config(&root, &args),
    }
}
