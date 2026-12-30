//! The commands a person types, run as a person runs them.

mod common;

use std::path::{Path, PathBuf};

use common::*;
use heeded::consts::ABOUT;
use serde_json::json;

fn status(repo: &Path) -> Vec<String> {
    let mut seen: Vec<String> = git_out(repo, &["status", "--porcelain", "-uall"])
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| line[3..].to_string())
        .collect();
    seen.sort();
    seen
}

#[test]
fn init_stamps_the_repo_root_from_anywhere_inside_it() {
    let lab = Lab::new("init-root");
    let repo = lab.repo(false);
    write(&repo, "deep/down/file.txt", "x\n");

    let ran = lab.bin(&repo.join("deep").join("down"), &["init"]);
    assert_eq!(ran.status, 0, "{}", ran.stderr);
    assert!(ran.stdout.starts_with(&format!("{}\n", repo.display())));
    assert!(ran.stdout.contains(&format!("created {HANDOFF}")));
    assert!(!ran.stdout.contains("no \"check\" script"));
    for file in stamped_in(NOTES) {
        assert!(exists(&repo.join(&file)), "{file}");
    }
    assert!(!exists(&repo.join("deep").join("down").join(NOTES)));

    let again = lab.bin(&lab.tmp, &["init", &repo.display().to_string()]);
    assert_eq!(again.status, 0);
    assert!(!again.stdout.contains("created"));
}

#[test]
fn init_stamps_an_empty_folder_and_a_second_run_changes_nothing() {
    let lab = Lab::new("init-plain");
    let dir = lab.dir("plain");

    let first = lab.bin(&dir, &["init"]);
    let lines: Vec<&str> = first.stdout.lines().skip(1).collect();
    let expected: Vec<String> = stamped_in(NOTES)
        .iter()
        .map(|file| format!("  created {file}"))
        .collect();
    assert_eq!(lines, expected);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&read(&dir.join(MARKER))).unwrap(),
        json!({ "about": ABOUT, "notes": NOTES })
    );
    // it is the first thing a session with no plugin reads there
    assert!(read(&dir.join(MARKER)).starts_with("{\n  \"about\": \"This file opts the repo in"));
    assert_eq!(read(&dir.join(NOTES).join(".gitignore")), "journal.jsonl\n");
    assert_eq!(
        read(&dir.join(HANDOFF)),
        read(Path::new("templates/notes/handoff.md"))
    );

    write(&dir, ".heeded/plan.md", "# Plan\n\nMine now.\n");
    let second = lab.bin(&dir, &["init", "--notes", "somewhere/else"]);
    assert!(
        second
            .stdout
            .lines()
            .skip(1)
            .all(|line| line.starts_with("  kept"))
    );
    assert_eq!(
        read(&dir.join(NOTES).join("plan.md")),
        "# Plan\n\nMine now.\n"
    );
    assert!(!exists(&dir.join("somewhere")));

    // a marker from an older heeded is told what heeded is, and keeps the
    // rest; one that says something of its own there keeps that too
    let old = lab.dir("older");
    write(
        &old,
        MARKER,
        "{ \"notes\": \"n\", \"permission\": { \"commit\": \"allow\" } }\n",
    );
    let ran = lab.bin(&old, &["init"]);
    assert!(ran.stdout.contains(&format!("  updated {MARKER}")));
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&read(&old.join(MARKER))).unwrap(),
        json!({ "about": ABOUT, "notes": "n", "permission": { "commit": "allow" } })
    );
    assert!(
        lab.bin(&old, &["init"])
            .stdout
            .contains(&format!("  kept    {MARKER}"))
    );
    let own = lab.dir("own-words");
    write(&own, MARKER, "{ \"about\": \"Ours.\", \"notes\": \"n\" }\n");
    assert!(
        lab.bin(&own, &["init"])
            .stdout
            .contains(&format!("  kept    {MARKER}"))
    );
    assert!(read(&own.join(MARKER)).contains("\"Ours.\""));
}

#[test]
fn init_puts_the_notes_where_it_is_told_and_keeps_what_is_there() {
    let lab = Lab::new("init-owned");
    let dir = lab.dir("owned");
    let manifest = "{ \"name\": \"theirs\", \"scripts\": { \"test\": \"x\" } }\n";
    let theirs = [".gitignore", "CLAUDE.md", "docs/manual.md", "package.json"];
    write(&dir, ".gitignore", "# curated\nnode_modules\n");
    write(&dir, "CLAUDE.md", "theirs\n");
    write(&dir, "docs/manual.md", "a product\n");
    write(&dir, "package.json", manifest);
    write(&dir, "private/notes/plan.md", "theirs\n");
    let before: Vec<String> = theirs.iter().map(|file| read(&dir.join(file))).collect();

    let ran = lab.bin(&dir, &["init", "--notes", "private/notes"]);
    let done: Vec<(String, String)> = ran
        .stdout
        .lines()
        .skip(1)
        .filter(|line| line.starts_with("  "))
        .map(|line| {
            let (did, file) = line.trim().split_once(' ').unwrap();
            (file.trim().to_string(), did.to_string())
        })
        .collect();
    let files: Vec<String> = done.iter().map(|(file, _)| file.clone()).collect();
    let did = |file: &str| {
        done.iter()
            .find(|(own, _)| own == file)
            .map(|(_, did)| did.clone())
    };

    assert_eq!(files, stamped_in("private/notes"));
    assert_eq!(did("private/notes/handoff.md").as_deref(), Some("created"));
    assert_eq!(did("private/notes/plan.md").as_deref(), Some("kept"));
    assert_eq!(did("package.json").as_deref(), Some("kept"));
    assert!(ran.stdout.contains("no \"check\" script"));
    assert_eq!(
        read(&dir.join("private").join("notes").join("plan.md")),
        "theirs\n"
    );
    let after: Vec<String> = theirs.iter().map(|file| read(&dir.join(file))).collect();
    assert_eq!(after, before);
    let docs: Vec<_> = std::fs::read_dir(dir.join("docs"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(docs, vec!["manual.md"]);
}

#[test]
fn init_notes_elsewhere_keep_the_journal_ignored() {
    let lab = Lab::new("init-notes");
    let repo = lab.repo(false);
    let ran = lab.bin(&repo, &["init", "--notes", "agent/notes"]);

    assert_eq!(ran.status, 0);
    assert!(ran.stdout.contains("created agent/notes/handoff.md"));
    assert!(!exists(&repo.join(NOTES)));

    let session = lab.session(&repo, "notes");
    session.start();
    session.edit("work.txt", "work\n");

    assert!(exists(
        &repo.join("agent").join("notes").join("journal.jsonl")
    ));
    assert!(!git_out(&repo, &["status", "--porcelain", "-uall"]).contains("journal.jsonl"));
    assert!(
        session
            .stop()
            .stderr
            .contains(&native(Path::new("agent"), "notes"))
    );
}

#[test]
fn init_keeps_the_private_notes_apart_and_out_of_git() {
    let lab = Lab::new("init-apart");
    let repo = lab.repo(false);

    let ran = lab.bin(
        &repo,
        &[
            "init",
            "--notes",
            "docs",
            "--private",
            ".private",
            "--tracked",
        ],
    );
    assert_eq!(ran.status, 0, "{}", ran.stderr);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&read(&repo.join(MARKER))).unwrap(),
        json!({ "about": ABOUT, "notes": "docs", "privateNotes": ".private" })
    );
    assert_eq!(read(&repo.join(".private/.gitignore")), "*\n");
    assert!(exists(&repo.join(".private/handoff.md")));
    assert!(!exists(&repo.join("docs/handoff.md")));
    assert_eq!(
        status(&repo),
        [
            MARKER,
            "docs/.gitattributes",
            "docs/.gitignore",
            "docs/decisions/README.md",
            "docs/plan.md",
            "docs/rework.jsonl",
            "package.json",
        ]
    );

    let moved = lab.bin(&repo, &["moves"]);
    assert!(moved.stdout.contains(&native(&repo, ".private/handoff.md")));

    let other = lab.repo(false);
    write(&other, "own/README.md", "a checkout of its own\n");
    let kept = lab.bin(&other, &["init", "--private", "own"]);
    assert_eq!(kept.status, 0, "{}", kept.stderr);
    assert!(exists(&other.join("own/handoff.md")));
    assert!(!exists(&other.join("own/.gitignore")));
}

#[test]
fn init_keeps_what_it_creates_out_of_git_unless_told_tracked() {
    let lab = Lab::new("init-private");
    let mut tracked: Vec<String> = stamped_in(NOTES)
        .into_iter()
        .filter(|file| file != JOURNAL)
        .collect();
    tracked.sort();
    let cases: [(&[&str], Vec<String>, bool); 3] = [
        (&[], vec![], true),
        (&["--notes", "agent/notes"], vec![], true),
        (&["--tracked"], tracked, false),
    ];

    for (args, seen, hidden) in cases {
        let repo = lab.repo(false);
        let mut argv = vec!["init"];
        argv.extend(args);
        let ran = lab.bin(&repo, &argv);

        assert_eq!(ran.status, 0);
        assert_eq!(status(&repo), seen, "{args:?}");
        assert_eq!(
            ran.stdout.contains("updated .git/info/exclude"),
            hidden,
            "{args:?}"
        );
        assert!(!exists(&repo.join(".gitignore")));
        assert!(!lab.bin(&repo, &argv).stdout.contains("updated"));
    }
}

#[test]
fn init_hides_nothing_the_repo_already_had_or_already_ignores() {
    let lab = Lab::new("init-had");
    let repo = lab.repo(false);
    write(&repo, ".gitignore", "private\n");
    write(&repo, MARKER, "{ \"notes\": \"private/notes\" }\n");
    write(
        &repo,
        "package.json",
        "{ \"scripts\": { \"check\": \"x\" } }\n",
    );
    assert!(!lab.bin(&repo, &["init"]).stdout.contains("exclude"));

    let stamped = lab.repo(true);
    write(
        &stamped,
        "package.json",
        "{ \"scripts\": { \"check\": \"x\" } }\n",
    );
    let again = lab.bin(&stamped, &["init"]);
    assert_eq!(again.status, 0);
    assert!(!again.stdout.contains("exclude"));
}

#[test]
fn init_says_so_when_the_repo_has_no_check() {
    let lab = Lab::new("init-check");
    let repo = lab.repo(false);
    write(&repo, "package.json", "{ \"name\": \"theirs\" }\n");

    assert!(
        lab.bin(&repo, &["init"])
            .stdout
            .contains("no \"check\" script")
    );
}

#[test]
fn init_stamps_no_package_json_for_another_oracle() {
    let lab = Lab::new("init-oracle");
    let repo = lab.repo(false);
    write(
        &lab.home,
        "config.json",
        &json!({ "checks": { "oracle": "just check" } }).to_string(),
    );

    let ran = lab.bin(&repo, &["init"]);
    assert_eq!(ran.status, 0, "{}", ran.stderr);
    assert!(!ran.stdout.contains("package.json"), "{}", ran.stdout);
    assert!(!exists(&repo.join("package.json")));
    assert!(!status(&repo).contains(&"package.json".to_string()));
}

#[test]
fn heeded_fails_with_a_reason_not_a_stack() {
    let lab = Lab::new("fails");
    let repo = lab.repo(false);
    let broken = lab.repo(false);
    write(&broken, MARKER, "not json");
    let marker = broken.join(MARKER).display().to_string();
    let cases: [(&Path, &[&str], String); 7] = [
        (&lab.tmp, &["nope"], "No command \"nope\".".to_string()),
        (
            &lab.tmp,
            &["help", "nope"],
            "No command \"nope\".".to_string(),
        ),
        (
            &lab.tmp,
            &["config", "--global", "--local"],
            "Pick one of".to_string(),
        ),
        (
            &repo,
            &["moves"],
            format!("{} has no {MARKER}", repo.display()),
        ),
        (&repo, &["init", "--nope"], "Unknown option".to_string()),
        (&broken, &["moves"], format!("{marker} must be JSON")),
        (&broken, &["init"], format!("{marker} must be JSON")),
    ];

    for (cwd, args, said) in cases {
        let ran = lab.bin(cwd, args);
        assert_eq!(ran.status, 1, "{said}");
        assert!(ran.stderr.starts_with(&said), "{said}: {}", ran.stderr);
    }
}

#[test]
fn moves_lists_what_is_owed_with_the_time_and_the_file() {
    let lab = Lab::new("moves");
    let session = lab.started(true);
    let quiet = lab.bin(&session.repo, &["moves"]).stdout;
    let lines: Vec<&str> = quiet.lines().collect();
    let now = lines[0].strip_prefix("Now: ").unwrap();
    assert!(now.len() == 17 && now.ends_with('Z') && now.as_bytes()[10] == b'T');
    assert_eq!(
        lines[1],
        format!("Handoff: {}", native(&session.repo, HANDOFF))
    );
    assert_eq!(lines[2], "No moves since it was last written.");

    session.edit("one.txt", "one\n");
    session.edit(HANDOFF, "# Handoff\n\nAdded one.\n");
    session.edit("two.txt", "two\n");
    session.bash("Commit it", || {
        git(&session.repo, &["add", "-A"]);
        git(&session.repo, &["commit", "-q", "-m", "Work"]);
    });

    let owed = lab.bin(&session.repo, &["moves"]);
    assert_eq!(owed.status, 0);
    assert!(
        owed.stdout
            .ends_with("written:\n- Edit two.txt\n- Bash Commit it\n")
    );
    assert!(!owed.stdout.contains("one.txt"));
}

#[test]
fn streams_lists_each_line_of_work_until_it_is_folded_in_and_dropped() {
    let lab = Lab::new("streams");
    let repo = lab.repo(false);
    assert_eq!(lab.bin(&repo, &["init"]).status, 0);
    let main = lab.session(&repo, "main");
    main.start();
    let none = lab.bin(&repo, &["streams"]).stdout;
    assert!(none.contains(&format!("Main checkout: {}", repo.display())));
    assert!(none.contains(&format!("  Handoff: {}", native(&repo, HANDOFF))));
    assert!(none.contains("No streams."));

    let side = lab.stream(&repo, "side", "side");
    let other = lab.stream(&repo, "other", "other");
    let home = PathBuf::from(native(&repo, ".heeded/streams/side"));
    let handoff = home.join("handoff.md");
    let commit = |at: &Path, message: &str| {
        git(at, &["add", "-A"]);
        git(at, &["commit", "-q", "-m", message]);
    };
    side.start();
    other.start();
    side.edit("lib/side.js", "side\n");
    side.edit("shared.txt", "side\n");
    other.edit("shared.txt", "other\n");
    write(&repo, "main.txt", "main\n");
    commit(&repo, "Main work");

    let board = lab.bin(&side.tree, &["streams"]).stdout;
    assert!(board.contains(&format!("- side: branch side, in {}", side.tree.display())));
    assert!(board.contains(&format!(
        "  Handoff: {} (last session: none yet",
        handoff.display()
    )));
    assert!(board.contains("2 moves since, the newest at 20"));
    assert!(board.contains("  Changed, and not in the main checkout (2): lib/side.js, shared.txt"));
    assert!(board.contains("Changed in more than one place:\n- shared.txt: other, side"));
    assert!(!board.contains("main.txt"));
    assert!(!board.contains("Done with"));

    let early = lab.bin(&repo, &["streams", "--drop", "side"]);
    assert_eq!(early.status, 1);
    assert!(early.stderr.contains("is not done with"));
    assert!(
        lab.bin(&repo, &["streams", "--drop", "nope"])
            .stderr
            .contains("No stream")
    );

    // its branch merged, the main checkout is asked to take in what it left
    side.edit(
        handoff.to_str().unwrap(),
        "# Handoff\n\nLast session: 2026-12-01T10:00Z (test)\n",
    );
    commit(&side.tree, "Side work");
    git(&repo, &["merge", "-q", "--no-edit", "side"]);
    let fold = format!(
        "`side`: its branch is merged into the main checkout's. Read {}, carry",
        handoff.display()
    );
    let board = lab.bin(&repo, &["streams"]).stdout;
    assert!(board.contains(&format!("  Done with: {fold}")));
    assert!(board.contains("(last session: 2026-12-01T10:00Z (test)), no moves since"));
    // what side changed is now the main checkout's, and other's to meet
    assert!(
        board.contains("Changed in more than one place:\n- shared.txt: other, the main checkout")
    );
    let owed = lab.bin(&repo, &["moves"]).stdout;
    assert!(owed.contains(&format!(
        "Streams done with, to fold into this handoff:\n- {fold}"
    )));
    assert!(lab.session(&repo, "next").start().stdout.contains(&fold));
    assert!(
        !lab.bin(&side.tree, &["moves"])
            .stdout
            .contains("Streams done with")
    );

    // not from the worktree it would take away
    let inside = lab.bin(&side.tree, &["streams", "--drop", "side"]);
    assert_eq!(inside.status, 1);
    assert!(inside.stderr.contains("Leave it first"));
    assert!(exists(&home));

    // the worktree and the branch go too, now that git agrees they hold
    // nothing the main checkout lacks
    let dropped = lab.bin(&repo, &["streams", "--drop", "side"]);
    assert_eq!(dropped.status, 0, "{}", dropped.stderr);
    assert_eq!(
        dropped.stdout,
        format!(
            "removed {}\nremoved branch side\nremoved {}\n",
            side.tree.display(),
            home.display()
        )
    );
    assert!(!exists(&home));
    assert!(!exists(&side.tree));
    assert!(git_out(&repo, &["branch", "--list", "side"]).is_empty());
    let board = lab.bin(&repo, &["streams"]).stdout;
    assert!(!board.contains("- side:"));
    assert!(board.contains("- other: branch other"));
    assert!(
        !lab.bin(&repo, &["moves"])
            .stdout
            .contains("Streams done with")
    );

    // a stream whose worktree and branch are gone is done with too
    let at = other.tree.display().to_string();
    git(&repo, &["worktree", "remove", "--force", &at]);
    git(&repo, &["branch", "-q", "-D", "other"]);
    let board = lab.bin(&repo, &["streams"]).stdout;
    assert!(board.contains("- other: branch other, which is gone"));
    assert!(board.contains(
        "  Done with: `other`: its branch is gone, and nothing was handed off in it. Run"
    ));
    assert_eq!(lab.bin(&repo, &["streams", "--drop", "other"]).status, 0);
    assert!(lab.bin(&repo, &["streams"]).stdout.contains("No streams."));
}

#[test]
fn stream_start_makes_a_worktree_ready_and_land_brings_it_back() {
    let lab = Lab::new("stream-cmd");
    let repo = lab.repo(false);
    assert_eq!(lab.bin(&repo, &["init"]).status, 0);
    let tree = repo.join(".worktrees").join("feature-search");
    let handoff = PathBuf::from(native(&repo, ".heeded/streams/feature-search/handoff.md"));
    let commit = |at: &Path, message: &str| {
        git(at, &["add", "-A"]);
        git(at, &["commit", "-q", "-m", message]);
    };

    let started = lab.bin(&repo, &["stream", "start", "feature/search"]);
    assert_eq!(started.status, 0, "{}", started.stderr);
    assert!(
        started
            .stdout
            .starts_with(&format!("Worktree: {}\n", tree.display()))
    );
    assert!(
        started
            .stdout
            .contains("a stream of its own, `feature-search`, on branch feature/search")
    );
    assert!(started.stdout.contains(&format!(
        "{} is a blank heeded just wrote",
        handoff.display()
    )));
    assert!(started.stdout.contains("EnterWorktree"));
    assert!(exists(&tree.join("README.md")));
    assert!(exists(&handoff));
    // hidden from git, so a plain add in the main checkout leaves it be
    git(&repo, &["add", "-A"]);
    assert!(status(&repo).is_empty());

    // asked for again, it is found, not made twice; and never the main
    // checkout's own branch, or a name no branch can have
    let again = lab.bin(&repo, &["stream", "start", "feature/search"]);
    assert_eq!(again.status, 0, "{}", again.stderr);
    assert!(
        again
            .stdout
            .starts_with(&format!("Worktree: {}\n", tree.display()))
    );
    let own = git_out(&repo, &["branch", "--show-current"]);
    assert!(
        lab.bin(&repo, &["stream", "start", own.trim()])
            .stderr
            .contains("needs a branch of its own")
    );
    assert!(
        lab.bin(&repo, &["stream", "start", "a..b"])
            .stderr
            .contains("not a name a branch can have")
    );
    assert!(
        lab.bin(&repo, &["stream"])
            .stderr
            .contains("heeded stream start <branch>")
    );

    // the folder is Claude Code's own when Claude Code runs the command,
    // and the owner's when they have named one
    let claudes = lab.bin_as_claude(&repo, &["stream", "start", "by-claude"]);
    let there = repo.join(".claude").join("worktrees").join("by-claude");
    assert!(
        claudes
            .stdout
            .starts_with(&format!("Worktree: {}\n", there.display()))
    );
    let plain = read(&repo.join(MARKER));
    write(
        &repo,
        MARKER,
        &json!({ "notes": NOTES, "streams": { "worktrees": "trees/" } }).to_string(),
    );
    let named = lab.bin_as_claude(&repo, &["stream", "start", "by-name"]);
    let there = repo.join("trees").join("by-name");
    assert!(
        named
            .stdout
            .starts_with(&format!("Worktree: {}\n", there.display()))
    );
    write(
        &repo,
        MARKER,
        &json!({ "notes": NOTES, "streams": { "worktrees": "../out" } }).to_string(),
    );
    assert!(
        lab.bin(&repo, &["stream", "start", "outside"])
            .stderr
            .contains("must be a folder inside the repo")
    );
    write(&repo, MARKER, &plain);
    git(&repo, &["add", "-A"]);
    assert!(status(&repo).is_empty());

    // landing waits for the work to be committed and handed off
    let side = lab.session(&repo, "side");
    let at = |event: &str, extra: serde_json::Value| {
        let mut input = json!({ "cwd": tree.display().to_string() });
        input
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        side.hook(event, input)
    };
    let edit = |file: &Path, text: &str| {
        std::fs::write(file, text).unwrap();
        at(
            "PostToolUse",
            json!({ "tool_name": "Write", "tool_input": { "file_path": file.display().to_string() } }),
        )
    };
    at("SessionStart", json!({}));
    edit(&tree.join("search.txt"), "search\n");
    let loose = lab.bin(&tree, &["stream", "land"]);
    assert_eq!(loose.status, 1);
    assert!(loose.stderr.contains("not committed: search.txt"));
    commit(&tree, "Add search");
    at(
        "PostToolUse",
        json!({ "tool_name": "Bash", "tool_input": { "description": "Commit it" } }),
    );
    let owed = lab.bin(&tree, &["stream", "land"]);
    assert_eq!(owed.status, 1);
    assert!(
        owed.stderr
            .contains("2 moves since its handoff was written")
    );
    edit(&handoff, "# Handoff\n\nLast session: now (test)\n");

    // and for the main branch to be something it already has
    write(&repo, "main.txt", "main\n");
    commit(&repo, "Main work");
    let behind = lab.bin(&tree, &["stream", "land"]);
    assert_eq!(behind.status, 1);
    assert!(
        behind
            .stderr
            .contains(&format!("`git merge {}`", own.trim()))
    );
    git(&tree, &["merge", "-q", "--no-edit", own.trim()]);

    assert!(
        lab.bin(&repo, &["stream", "land"])
            .stderr
            .contains("name one: heeded stream land <name>")
    );
    let landed = lab.bin(&tree, &["stream", "land"]);
    assert_eq!(landed.status, 0, "{}", landed.stderr);
    assert!(landed.stdout.starts_with(&format!(
        "Landed: feature/search is in {} in {}.",
        own.trim(),
        repo.display()
    )));
    assert!(landed.stdout.contains("ExitWorktree"));
    assert!(
        landed
            .stdout
            .contains("heeded streams --drop feature-search")
    );
    assert!(exists(&repo.join("search.txt")));

    // from the main checkout it is named, and landing twice is no error
    let named = lab.bin(&repo, &["stream", "land", "feature/search"]);
    assert_eq!(named.status, 0, "{}", named.stderr);
    assert!(!named.stdout.contains("ExitWorktree"));

    let dropped = lab.bin(&repo, &["streams", "--drop", "feature-search"]);
    assert_eq!(dropped.status, 0, "{}", dropped.stderr);
    assert!(!exists(&tree));
    let board = lab.bin(&repo, &["streams"]).stdout;
    assert!(!board.contains("- feature-search:"));
    assert!(board.contains("- by-claude:") && board.contains("- by-name:"));
}

#[test]
fn stream_close_ends_a_review_and_loses_nothing_unasked() {
    let lab = Lab::new("stream-close");
    let repo = lab.repo(false);
    assert_eq!(lab.bin(&repo, &["init"]).status, 0);
    let commit = |at: &Path, message: &str| {
        git(at, &["add", "-A"]);
        git(at, &["commit", "-q", "-m", message]);
    };
    let ran = |at: &Path, args: &[&str]| {
        let done = lab.bin(at, args);
        assert_eq!(done.status, 0, "{args:?}: {}", done.stderr);
        done.stdout
    };
    let tree = repo.join(".worktrees").join("pr");
    let home = PathBuf::from(native(&repo, ".heeded/streams/pr"));

    // someone else's branch: on a remote, fetched, with no branch here
    let origin = lab.dir("origin");
    git(&origin, &["init", "-q", "--bare"]);
    git(
        &repo,
        &["remote", "add", "origin", &origin.display().to_string()],
    );
    git(&repo, &["checkout", "-q", "-b", "pr"]);
    write(&repo, "theirs.txt", "theirs\n");
    commit(&repo, "Their work");
    git(&repo, &["push", "-q", "origin", "pr"]);
    git(&repo, &["checkout", "-q", "-"]);
    git(&repo, &["branch", "-q", "-D", "pr"]);
    git(&repo, &["fetch", "-q", "origin"]);

    // starting a stream on it checks it out, tracking theirs
    ran(&repo, &["stream", "start", "pr"]);
    assert!(exists(&tree.join("theirs.txt")));
    assert_eq!(
        git_out(&tree, &["rev-parse", "--abbrev-ref", "pr@{upstream}"]).trim(),
        "origin/pr"
    );

    // looked at and left untouched: closing it loses nothing, asks for
    // nothing, and leaves the project nothing to record
    let closed = ran(&tree, &["stream", "close"]);
    assert!(closed.starts_with("Closed: stream pr will not be merged.\n"));
    assert!(closed.contains("Leave the worktree"));
    assert!(!closed.contains("heeded:handoff"));
    assert!(exists(&tree), "not from inside the worktree");
    let told = ran(&repo, &["moves"]);
    assert!(told.contains(
        "- `pr`: it was closed without merging, and nothing was handed off in it. Run \
`heeded streams --drop pr`."
    ));
    let dropped = ran(&repo, &["streams", "--drop", "pr"]);
    assert_eq!(
        dropped,
        format!(
            "removed {}\nremoved branch pr\nremoved {}\n",
            tree.display(),
            home.display()
        )
    );
    assert!(!exists(&tree) && !exists(&home));
    assert!(git_out(&repo, &["branch", "--list", "pr"]).is_empty());
    assert!(!git_out(&repo, &["branch", "-r", "--list", "origin/pr"]).is_empty());

    // tried something out: closing would lose it, so it is refused until
    // the owner lets it go
    ran(&repo, &["stream", "start", "pr"]);
    write(&tree, "trial.txt", "trial\n");
    let refused = lab.bin(&repo, &["stream", "close", "pr"]);
    assert_eq!(refused.status, 1);
    assert!(
        refused
            .stderr
            .contains("would lose work not committed (trial.txt)")
    );
    assert!(refused.stderr.contains("heeded stream close pr --discard"));
    commit(&tree, "A trial");
    let refused = lab.bin(&repo, &["stream", "close", "pr"]);
    assert!(
        refused
            .stderr
            .contains("1 commit on no other branch or remote here")
    );
    assert!(exists(&tree.join("trial.txt")));
    let closed = ran(&repo, &["stream", "close", "pr", "--discard"]);
    assert_eq!(
        closed,
        format!(
            "Closed: stream pr will not be merged.\nremoved {}\nremoved branch pr\nremoved {}\n",
            tree.display(),
            home.display()
        )
    );
    assert!(!exists(&tree));

    // found something: the handoff is kept for the project's to carry
    ran(&repo, &["stream", "start", "pr"]);
    let side = lab.session(&repo, "reviewer");
    let at = |event: &str, extra: serde_json::Value| {
        let mut input = json!({ "cwd": tree.display().to_string() });
        input
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        side.hook(event, input)
    };
    at("SessionStart", json!({}));
    let handoff = home.join("handoff.md");
    std::fs::write(
        &handoff,
        "# Handoff\n\nLast session: now (test)\n\n## Open\n\n- A bug.\n",
    )
    .unwrap();
    at(
        "PostToolUse",
        json!({ "tool_name": "Write", "tool_input": { "file_path": handoff.display().to_string() } }),
    );
    let closed = ran(&repo, &["stream", "close", "pr"]);
    assert!(closed.contains(&format!("removed {}\nremoved branch pr\n", tree.display())));
    assert!(closed.contains("heeded:handoff"));
    assert!(closed.contains("`heeded streams --drop pr` removes the stream's folder."));
    assert!(exists(&handoff));
    let told = ran(&repo, &["moves"]);
    assert!(told.contains(&format!(
        "- `pr`: it was closed without merging. Read {}, carry",
        handoff.display()
    )));
    assert_eq!(
        ran(&repo, &["streams", "--drop", "pr"]),
        format!("removed {}\n", home.display())
    );

    // a new branch can start where it is told to, and a merged stream is
    // dropped, not closed
    let first = git_out(&repo, &["rev-list", "--max-parents=0", "HEAD"]);
    ran(&repo, &["stream", "start", "old", "--from", first.trim()]);
    let old = repo.join(".worktrees").join("old");
    assert_eq!(git_out(&old, &["rev-parse", "HEAD"]), first);
    assert!(
        lab.bin(&repo, &["stream", "close"])
            .stderr
            .contains("name one: heeded stream close <name>")
    );
}

#[test]
fn closing_a_stream_with_tracked_notes_keeps_what_it_handed_off() {
    let lab = Lab::new("close-tracked");
    let repo = lab.repo(false);
    assert_eq!(lab.bin(&repo, &["init", "--tracked"]).status, 0);
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "Stamp"]);
    assert_eq!(lab.bin(&repo, &["stream", "start", "review"]).status, 0);
    let tree = repo.join(".worktrees").join("review");

    // the stream's folder is in its own worktree, which is about to go
    let theirs = tree.join(".heeded/streams/review/handoff.md");
    assert!(exists(&theirs));
    let found = "# Handoff\n\nLast session: now (test)\n\n## Open\n\n- A bug.\n";
    std::fs::write(&theirs, found).unwrap();

    let closed = lab.bin(&repo, &["stream", "close", "review"]);
    assert_eq!(closed.status, 0, "{}", closed.stderr);
    assert!(!exists(&tree));
    let kept = repo.join(".heeded/streams/review/handoff.md");
    assert_eq!(read(&kept), found);
    let told = lab.bin(&repo, &["moves"]).stdout;
    assert!(told.contains(&format!(
        "- `review`: it was closed without merging. Read {}, carry",
        native(&repo, ".heeded/streams/review/handoff.md")
    )));
    assert_eq!(lab.bin(&repo, &["streams", "--drop", "review"]).status, 0);
    assert!(!exists(&kept));
}

#[test]
fn handoff_writes_the_checkouts_own_handoff_or_leaves_it_alone() {
    let lab = Lab::new("handoff-cmd");
    let repo = lab.repo(false);
    assert_eq!(lab.bin(&repo, &["init"]).status, 0);
    let file = repo.join(HANDOFF);
    let say = |at: &Path, args: &[&str], text: &str| lab.bin_at(&lab.home, at, args, Some(text));

    // from stdin, and from a file named relative to where it is run
    let wrote = say(&repo, &["handoff"], &handed("one"));
    assert_eq!(wrote.status, 0, "{}", wrote.stderr);
    assert_eq!(wrote.stdout, format!("wrote {}\n", native(&repo, HANDOFF)));
    assert_eq!(read(&file), handed("one"));
    let drafts = lab.dir("drafts");
    // Windows PowerShell puts a byte order mark on the files it writes
    write(&drafts, "draft.md", &format!("\u{feff}{}", handed("two")));
    let draft = drafts.join("draft.md").display().to_string();
    assert_eq!(lab.bin(&repo, &["handoff", "--from", &draft]).status, 0);
    assert_eq!(read(&file), handed("two"));
    write(&repo, "sub/near.md", &handed("three"));
    assert_eq!(
        lab.bin(&repo.join("sub"), &["handoff", "--from", "near.md"])
            .status,
        0
    );
    assert_eq!(read(&file), handed("three"));

    // anything that is not a handoff leaves the old one as it was
    let bare = handed("x").replace("Last session: ", "Last: ");
    let short = handed("x").replace("## Open\n\n", "");
    let cases: [(&[&str], &str, &str); 7] = [
        (&["handoff"], "", "`# Handoff` as its first line"),
        (&["handoff"], &bare, "a `Last session: ` line"),
        (&["handoff"], &short, "`## Did`, `## Did not`, `## Open`"),
        (&["handoff"], &handed("three"), "already says exactly that"),
        (&["handoff", "--from", "nope.md"], "", "nope.md"),
        (&["handoff", "elsewhere"], &handed("x"), "heeded handoff ["),
        (&["handoff", "--from"], "", "argument missing"),
    ];
    for (args, text, why) in cases {
        let ran = say(&repo, args, text);
        assert_eq!(ran.status, 1, "{args:?} {text}");
        assert!(ran.stderr.contains(why), "{args:?}: {}", ran.stderr);
        assert_eq!(read(&file), handed("three"));
    }
    std::fs::write(drafts.join("wide.md"), b"\xff\xfe#\0").unwrap();
    let wide = drafts.join("wide.md").display().to_string();
    assert!(
        lab.bin(&repo, &["handoff", "--from", &wide])
            .stderr
            .contains("not UTF-8")
    );

    let plain = lab.repo(false);
    assert!(
        say(&plain, &["handoff"], &handed("x"))
            .stderr
            .contains("heeded init")
    );
}

#[test]
fn decision_takes_the_text_of_a_record_from_a_file() {
    let lab = Lab::new("decision-from");
    let repo = lab.repo(false);
    assert_eq!(lab.bin(&repo, &["init"]).status, 0);
    let tree = lab.stream(&repo, "side", "side").tree;
    let body = "Proposed by: model\n\n## Context\n\nWhy.\n\n## Decision\n\nWhat.\n\n\
## Consequences\n\nCost.\n";
    write(&tree, "body.md", body);
    write(&tree, "short.md", "## Context\n\nWhy.\n");

    let refused = lab.bin(&tree, &["decision", "Half done", "--from", "short.md"]);
    assert_eq!(refused.status, 1);
    assert!(refused.stderr.contains("## Decision"), "{}", refused.stderr);

    let made = lab.bin(&tree, &["decision", "Kept whole", "--from", "body.md"]);
    let file = native(&repo, ".heeded/decisions/0001-kept-whole.md");
    assert_eq!(made.stdout, format!("created {file}\n"));
    let text = read(Path::new(&file));
    assert!(text.starts_with("# 0001: Kept whole\n\nDate: 20"));
    assert!(text.ends_with(&format!("Z\nStatus: accepted\n{body}")));
}

#[test]
fn decision_takes_the_next_number_past_every_branch_and_worktree() {
    let lab = Lab::new("decision");
    let repo = lab.repo(false);
    assert_eq!(lab.bin(&repo, &["init", "--tracked"]).status, 0);
    let commit = |at: &Path, message: &str| {
        git(at, &["add", "-A"]);
        git(at, &["commit", "-q", "-m", message]);
    };
    commit(&repo, "Stamp");
    let made = |at: &Path, title: &str| {
        let ran = lab.bin(at, &["decision", title]);
        assert_eq!(ran.status, 0, "{}", ran.stderr);
        ran.stdout.trim().to_string()
    };
    let record = |at: &Path, name: &str| native(at, &format!(".heeded/decisions/{name}"));

    let first = made(&repo, "The First: thing!");
    assert_eq!(
        first,
        format!("created {}", record(&repo, "0001-the-first-thing.md"))
    );
    let text = read(&repo.join(".heeded/decisions/0001-the-first-thing.md"));
    assert!(text.starts_with("# 0001: The First: thing!\n\nDate: 20"));
    assert!(text.contains("Z\nStatus: accepted\n\n## Context\n\n## Decision\n\n## Consequences\n"));
    commit(&repo, "Record 0001");

    // a record committed on a branch nobody has checked out
    git(&repo, &["checkout", "-q", "-b", "away"]);
    write(&repo, ".heeded/decisions/0007-far-ahead.md", "# 0007\n");
    commit(&repo, "Record 0007");
    git(&repo, &["checkout", "-q", "-"]);
    assert!(!exists(&repo.join(".heeded/decisions/0007-far-ahead.md")));
    assert!(made(&repo, "After the branch").ends_with("0008-after-the-branch.md"));

    // and one not committed yet, in another worktree
    let side = lab.stream(&repo, "side", "side");
    assert!(
        made(&side.tree, "In the stream").ends_with(&record(&side.tree, "0009-in-the-stream.md"))
    );
    assert!(made(&repo, "Back in main").ends_with("0010-back-in-main.md"));

    let empty = lab.bin(&repo, &["decision", "!!"]);
    assert_eq!(empty.status, 1);
    assert!(empty.stderr.contains("heeded decision <title>"));
}

#[test]
fn retro_appends_one_line_or_refuses_and_says_why() {
    let lab = Lab::new("retro");
    let repo = lab.repo(true);
    let good = [
        "retro",
        "--task",
        "Add init",
        "--outcome",
        "reworked",
        "--class",
        "spec-gap",
    ];
    let mut with_note = good.to_vec();
    with_note.extend(["--note", "docs/ was not ours"]);
    let ran = lab.bin(&repo, &with_note);
    let bad = lab.bin(
        &repo,
        &[
            "retro",
            "--task",
            "x",
            "--outcome",
            "kept",
            "--class",
            "spec-gap",
        ],
    );
    let lines = journal(&repo.join(NOTES).join("rework.jsonl"));

    assert_eq!(ran.status, 0);
    assert_eq!(bad.status, 1);
    assert!(bad.stderr.starts_with("Not logged, bad class-for-outcome."));
    assert_eq!(lines.len(), 1);
    let mut line = lines[0].clone();
    assert!(line["ts"].as_str().is_some_and(|ts| ts.ends_with('Z')));
    line["ts"] = json!(0);
    assert_eq!(
        line,
        json!({ "ts": 0, "task": "Add init", "outcome": "reworked", "failureClass": "spec-gap", "note": "docs/ was not ours" })
    );
    assert_eq!(lab.bin(&lab.repo(false), &good).status, 1);
}

#[test]
fn help_prints_the_summary_or_one_command_and_succeeds() {
    let lab = Lab::new("help");
    let cases: [&[&str]; 6] = [
        &[],
        &["help"],
        &["-h"],
        &["--help"],
        &["help", "config"],
        &["config", "--help"],
    ];

    for args in cases {
        let ran = lab.bin(&lab.tmp, args);
        assert_eq!(ran.status, 0, "{args:?}");
        assert_eq!(ran.stderr, "", "{args:?}");
    }
    assert!(
        lab.bin(&lab.tmp, &[])
            .stdout
            .contains("config   step through your settings")
    );
    assert!(
        lab.bin(&lab.tmp, &["config", "-h"])
            .stdout
            .starts_with("heeded config [dir]")
    );
    for topic in ["init", "moves", "handoff", "retro", "config", "help"] {
        assert!(
            lab.bin(&lab.tmp, &["help", topic])
                .stdout
                .starts_with(&format!("heeded {topic}")),
            "{topic}"
        );
    }
}

#[test]
fn version_says_which_build_this_is() {
    let lab = Lab::new("version");
    let wanted = format!(
        "heeded {}
",
        env!("CARGO_PKG_VERSION")
    );

    for args in [&["version"][..], &["--version"], &["init", "--version"]] {
        let ran = lab.bin(&lab.tmp, args);
        assert_eq!(ran.status, 0, "{args:?}");
        assert_eq!(ran.stdout, wanted, "{args:?}");
    }
}

fn global(key: &str) -> String {
    git_out(Path::new("."), &["config", "--global", key])
        .trim()
        .to_string()
}

#[test]
fn config_writes_the_user_config_once_and_shows_what_is_in_effect() {
    let lab = Lab::new("config-show");
    let home = lab.dir("home");
    let repo = lab.repo(true);
    let file = home.join("config.json");

    std::fs::remove_dir_all(&home).unwrap();
    let first = lab.bin_at(&home, &repo, &["config"], Some(""));
    let written: serde_json::Value = serde_json::from_str(&read(&file)).unwrap();
    assert_eq!(first.status, 0, "{}", first.stderr);
    assert!(
        first
            .stdout
            .starts_with(&format!("created {}\n", file.display()))
    );
    assert_eq!(
        written,
        json!({
            "permission": { "commit": "ask", "push": "ask" },
            "identity": { "name": global("user.name"), "email": global("user.email"), "attribution": "any" },
            "checks": { "oracle": "npm run check", "changelog": false, "quiet": [] },
            "streams": { "worktrees": "", "scratch": "" },
            "debug": { "trace": "" },
            "directives": {}
        })
    );

    write(
        &home,
        "config.json",
        &json!({ "permission": { "commit": "allow" }, "directives": { "voice": "Dry." } })
            .to_string(),
    );
    let second = lab.bin_at(&home, &repo, &["config"], Some(""));
    let shown: serde_json::Value =
        serde_json::from_str(&second.stdout[second.stdout.find('{').unwrap()..]).unwrap();

    assert!(
        second
            .stdout
            .starts_with(&format!("kept {}\n", file.display()))
    );
    assert_eq!(
        shown["permission"],
        json!({ "commit": "allow", "push": "ask" })
    );
    assert_eq!(shown["directives"], json!(["voice (4 characters)"]));
}

#[test]
fn config_global_and_local_write_the_file_from_answers() {
    let lab = Lab::new("config-answers");
    let home = lab.dir("home");
    let repo = lab.repo(true);

    let global = lab.bin_at(
        &home,
        &repo,
        &["config", "--global"],
        Some("allow\n\n\n\n\n\non\n\nvoice\nShort.\n"),
    );
    let written: serde_json::Value =
        serde_json::from_str(&read(&home.join("config.json"))).unwrap();
    assert_eq!(global.status, 0, "{}", global.stderr);
    assert!(
        global
            .stdout
            .contains(&format!("wrote {}", home.join("config.json").display()))
    );
    assert_eq!(written["permission"]["commit"], json!("allow"));
    assert_eq!(written["checks"]["changelog"], json!(true));
    assert_eq!(written["directives"], json!({ "voice": "Short." }));

    let local = lab.bin_at(
        &home,
        &repo,
        &["config", "--local"],
        Some("ask\n\n\n\n\n\n\n\nvoice\noff\n"),
    );
    let marker: serde_json::Value = serde_json::from_str(&read(&repo.join(MARKER))).unwrap();
    assert_eq!(local.status, 0, "{}", local.stderr);
    assert_eq!(
        marker,
        json!({
            "about": ABOUT, "notes": NOTES, "permission": { "commit": "ask" },
            "directives": { "voice": false }
        })
    );
    assert!(local.stdout.contains("(now inherited: allow)"));
    assert!(local.stdout.contains("\"directives\": []"));

    let unstamped = lab.bin_at(&home, &lab.repo(false), &["config", "--local"], Some(""));
    assert_eq!(unstamped.status, 1);
    assert!(unstamped.stderr.contains(&format!("has no {MARKER}")));
}

// a script line the way npm runs one; cmd takes its line unescaped
#[cfg(windows)]
fn shell(line: &str) -> std::process::Command {
    use std::os::windows::process::CommandExt;

    let mut command = std::process::Command::new("cmd");
    command.arg("/C").raw_arg(line);
    command
}

#[cfg(not(windows))]
fn shell(line: &str) -> std::process::Command {
    let mut command = std::process::Command::new("sh");
    command.args(["-c", line]);
    command
}

#[test]
fn the_stamped_check_fails_until_someone_wires_it_up() {
    let manifest: serde_json::Value =
        serde_json::from_str(&read(Path::new("templates/root/package.json"))).unwrap();
    let check = manifest["scripts"]["check"].as_str().unwrap();
    let ran = shell(check).output().unwrap();

    assert_eq!(ran.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&ran.stderr).contains("not wired up"));
}

// update, against a release served from local files

fn file_url(path: &Path) -> String {
    let path = path.display().to_string().replace('\\', "/");

    format!("file:///{}", path.trim_start_matches('/'))
}

struct Release {
    exe: PathBuf,
    api: PathBuf,
    files: PathBuf,
}

fn release(lab: &Lab, tag: &str, sum: Option<&str>) -> Release {
    let suffix = std::env::consts::EXE_SUFFIX;
    let build = std::fs::read(BIN).unwrap();
    let target = heeded::update::target().unwrap();
    let asset = heeded::update::asset_for(tag, target);
    let digest = sum.map_or_else(|| heeded::sha256::sha256(&build), str::to_string);
    let files = lab.dir("releases");
    write(
        &files,
        &format!("{tag}/SHA256SUMS"),
        &format!("{digest}  {asset}\n"),
    );
    std::fs::write(files.join(tag).join(&asset), &build).unwrap();
    let api = lab.dir("api").join("latest");
    std::fs::write(&api, json!({ "tag_name": tag }).to_string()).unwrap();
    let exe = lab.dir("bin").join(format!("heeded{suffix}"));
    std::fs::write(&exe, &build).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    Release { exe, api, files }
}

fn update(release: &Release, args: &[&str], claude: &str) -> Ran {
    let out = std::process::Command::new(&release.exe)
        .arg("update")
        .args(args)
        .env("HEEDED_RELEASES_API", file_url(&release.api))
        .env("HEEDED_RELEASES", file_url(&release.files))
        .env("HEEDED_CLAUDE", claude)
        .output()
        .unwrap();

    Ran {
        status: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"),
        stderr: String::from_utf8_lossy(&out.stderr).replace("\r\n", "\n"),
    }
}

fn beside(release: &Release, name: &str) -> bool {
    exists(
        &release
            .exe
            .with_file_name(format!("{name}{}", std::env::consts::EXE_SUFFIX)),
    )
}

#[test]
fn update_installs_a_newer_release_and_leaves_the_rest_alone() {
    let lab = Lab::new("update");
    let version = env!("CARGO_PKG_VERSION");
    let nowhere = lab.tmp.join("no-claude").display().to_string();

    let current = release(&lab, &format!("v{version}"), None);
    let ran = update(&current, &[], &nowhere);
    assert_eq!(ran.status, 0, "{}", ran.stderr);
    assert!(
        ran.stdout
            .contains(&format!("heeded {version} is up to date"))
    );

    let newer = release(&lab, "v99.0.0", None);
    let checked = update(&newer, &["--check"], &nowhere);
    assert_eq!(checked.status, 0, "{}", checked.stderr);
    assert!(checked.stdout.contains("v99.0.0 is out"));
    assert!(!beside(&newer, "heeded.old"));

    let ran = update(&newer, &[], &nowhere);
    assert_eq!(ran.status, 0, "{}", ran.stderr);
    assert!(
        ran.stdout
            .contains(&format!("to v99.0.0 (it says heeded {version})"))
    );
    assert!(ran.stdout.contains(
        "Claude Code was not found, so update the plugin yourself:\n  \
claude plugin marketplace update heeded\n  claude plugin update heeded@heeded"
    ));
    assert!(!beside(&newer, "heeded.download"));
    assert_eq!(beside(&newer, "heeded.old"), cfg!(windows));

    std::fs::write(&newer.api, json!({ "tag_name": "v0.0.1" }).to_string()).unwrap();
    assert_eq!(update(&newer, &[], &nowhere).status, 0);
    assert!(!beside(&newer, "heeded.old"));

    let failing = release(&lab, "v99.0.0", None);
    let ran = update(&failing, &[], "git");
    assert_eq!(ran.status, 0, "{}", ran.stderr);
    assert!(ran.stdout.contains(
        "claude plugin marketplace update heeded failed. Run it yourself, and what follows:"
    ));
}

#[test]
fn update_refuses_a_bad_download_and_changes_nothing() {
    let lab = Lab::new("update-bad");
    let nowhere = lab.tmp.join("no-claude").display().to_string();

    let tampered = release(&lab, "v99.0.0", Some(&"0".repeat(64)));
    let before = std::fs::read(&tampered.exe).unwrap();
    let ran = update(&tampered, &[], &nowhere);
    assert_eq!(ran.status, 1);
    assert!(
        ran.stderr.contains("does not match SHA256SUMS"),
        "{}",
        ran.stderr
    );
    assert!(ran.stderr.contains("Nothing was changed."));
    assert_eq!(std::fs::read(&tampered.exe).unwrap(), before);
    assert!(!beside(&tampered, "heeded.download"));
    assert!(!beside(&tampered, "heeded.old"));

    let gone = Release {
        api: lab.tmp.join("no-api"),
        ..release(&lab, "v99.0.0", None)
    };
    let ran = update(&gone, &[], &nowhere);
    assert_eq!(ran.status, 1);
    assert!(
        ran.stderr.starts_with("Could not reach file:///"),
        "{}",
        ran.stderr
    );
}

#[test]
fn stream_read_gives_a_session_scratch_that_git_never_sees() {
    let lab = Lab::new("scratch");
    let repo = lab.repo(false);
    assert_eq!(lab.bin(&repo, &["init"]).status, 0);
    let kept = repo.join(".scratch");
    let scratch = kept.join("how-the-guard-works");

    let ran = lab.bin(&repo, &["stream", "read", "how the guard works"]);
    assert_eq!(ran.status, 0, "{}", ran.stderr);
    assert!(ran.stdout.starts_with(&format!(
        "Read only: this session, in {}.\nScratch: {}\n",
        repo.display(),
        scratch.display()
    )));
    assert!(ran.stdout.contains("owes no handoff"));
    assert!(ran.stdout.contains("heeded stream write"));
    // the folder ignores itself, and a session's own is made by whoever
    // first writes there
    let ignore = read(&kept.join(".gitignore"));
    assert!(ignore.starts_with("# heeded: scratch") && ignore.ends_with("\n*\n"));
    assert!(!exists(&scratch));
    assert!(status(&repo).is_empty());

    // with no name it is named for the time
    let timed = lab.bin(&repo, &["stream", "read"]);
    let named =
        regex::Regex::new(r"(?m)^Scratch: .*[/\\]\.scratch[/\\]20\d\d-\d\d-\d\dT\d\d-\d\dZ$");
    assert!(named.unwrap().is_match(&timed.stdout), "{}", timed.stdout);

    // `heeded streams` lists what has been left, in every checkout
    assert!(!lab.bin(&repo, &["streams"]).stdout.contains("Scratch"));
    write(&repo, ".scratch/how-the-guard-works/table.txt", "1\n");
    assert_eq!(lab.bin(&repo, &["stream", "start", "side"]).status, 0);
    let tree = repo.join(".worktrees").join("side");
    let there = lab.bin(&tree, &["stream", "read", "review"]);
    let theirs = tree.join(".scratch").join("review");
    assert!(
        there
            .stdout
            .contains(&format!("Scratch: {}\n", theirs.display()))
    );
    write(&tree, ".scratch/review/notes.md", "fine\n");
    let board = lab.bin(&repo, &["streams"]).stdout;
    assert!(board.contains("Scratch from read-only sessions, thrown away once 7 days unwritten:"));
    assert!(board.contains(&format!("- {}, last written 20", scratch.display())));
    assert!(board.contains(&format!("- {}, last written 20", theirs.display())));
    assert!(status(&repo).is_empty());
    assert!(git_out(&tree, &["status", "--porcelain"]).is_empty());

    // a folder that is there already and not heeded's is never taken over
    let marked = |scratch: &str| {
        write(
            &repo,
            MARKER,
            &json!({ "notes": NOTES, "streams": { "scratch": scratch } }).to_string(),
        )
    };
    // not even the private notes, which ignore themselves the same way
    write(&repo, "tmp/keep.txt", "keep\n");
    for theirs in ["tmp", NOTES] {
        marked(theirs);
        let taken = lab.bin(&repo, &["stream", "read"]);
        assert_eq!(taken.status, 1);
        assert!(taken.stderr.contains("not a scratch folder heeded made"));
    }
    assert!(!exists(&repo.join("tmp").join(".gitignore")));
    marked("../out");
    assert!(
        lab.bin(&repo, &["stream", "read"])
            .stderr
            .contains("streams.scratch must be a folder inside the repo")
    );
    marked("notes/scratch/");
    let nested = lab.bin(&repo, &["stream", "read", "x"]);
    let at = repo.join("notes").join("scratch").join("x");
    assert!(
        nested
            .stdout
            .contains(&format!("Scratch: {}\n", at.display()))
    );

    // write takes no argument, and both need a stamped repo
    let back = lab.bin(&repo, &["stream", "write"]);
    assert_eq!(back.status, 0, "{}", back.stderr);
    assert!(
        back.stdout
            .starts_with("Write: a read-only session that ran this writes in ")
    );
    for args in [
        &["stream", "write", "x"][..],
        &["stream", "read", "a", "b"][..],
    ] {
        let ran = lab.bin(&repo, args);
        assert_eq!(ran.status, 1);
        assert!(ran.stderr.contains("heeded stream read [name]"));
    }
    let bare = lab.repo(false);
    assert!(
        lab.bin(&bare, &["stream", "read"])
            .stderr
            .contains("Stamp it with: heeded init")
    );
}
