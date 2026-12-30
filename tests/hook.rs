//! The hook as Claude Code and Cursor run it, against real repos.

mod common;

use common::*;
use serde_json::json;

#[test]
fn stop_passes_when_the_session_did_no_work() {
    let lab = Lab::new("idle");
    let session = lab.started(true);

    assert_eq!(session.stop().status, 0);
    assert!(session.journal().is_empty());
}

#[test]
fn an_unstamped_repo_is_left_alone_journal_and_all() {
    let lab = Lab::new("unstamped");
    let session = lab.started(false);
    session.edit("work.txt", "work\n");

    assert_eq!(session.stop().status, 0);
    assert!(!exists(&session.repo.join(JOURNAL)));
}

#[test]
fn stop_refuses_after_work_until_the_handoff_is_written() {
    let lab = Lab::new("owed");
    let session = lab.started(true);
    session.edit("lib/work.js", "work\n");

    let refused = session.stop();
    assert_eq!(refused.status, 2);
    assert!(refused.stderr.contains(&native(&session.repo, HANDOFF)));
    assert!(refused.stderr.contains("- Edit lib/work.js"));
    assert!(refused.stderr.contains("heeded:handoff skill"));

    session.edit(HANDOFF, "# Handoff\n\nAdded work.\n");
    assert_eq!(session.stop().status, 0);
}

#[test]
fn work_after_the_handoff_makes_it_stale_again() {
    let lab = Lab::new("stale");
    let session = lab.started(true);
    session.edit("one.txt", "one\n");
    session.edit(HANDOFF, "# Handoff\n\nAdded one.\n");
    session.edit("two.txt", "two\n");

    let refused = session.stop();
    assert_eq!(refused.status, 2);
    assert!(refused.stderr.contains("- Edit two.txt"));
    assert!(!refused.stderr.contains("one.txt"));

    session.edit(HANDOFF, "# Handoff\n\nAdded one and two.\n");
    assert_eq!(session.stop().status, 0);

    session.prompt();
    session.edit("three.txt", "three\n");
    assert_eq!(session.stop().status, 2);
}

#[test]
fn the_journal_records_each_move_by_description_for_commands() {
    let lab = Lab::new("journal");
    let session = lab.started(true);
    session.edit("one.txt", "one\n");
    session.bash("Look around", || {});
    session.bash("Commit it", || {
        git(&session.repo, &["add", "-A"]);
        git(&session.repo, &["commit", "-q", "-m", "Work"]);
    });
    session.edit(HANDOFF, "# Handoff\n\nCommitted one.\n");

    let entries = session.journal();
    let raw = read(&session.repo.join(JOURNAL));
    let seen: Vec<_> = entries
        .iter()
        .map(|e| (e["tool"].clone(), e["what"].clone(), e["handoff"].clone()))
        .collect();

    assert_eq!(
        seen,
        vec![
            (json!("Edit"), json!("one.txt"), json!(false)),
            (json!("Bash"), json!("Commit it"), json!(false)),
            (json!("Edit"), json!(HANDOFF), json!(true)),
        ]
    );
    assert!(
        entries
            .iter()
            .all(|entry| entry["session"] == json!(session.id))
    );
    assert!(entries.iter().all(|entry| {
        entry["ts"]
            .as_str()
            .is_some_and(|ts| ts.len() == 24 && ts.ends_with('Z'))
    }));
    assert!(!raw.contains("hunter2"));
    assert_eq!(session.stop().status, 0);
}

#[test]
fn changes_nobody_journaled_are_caught_at_stop() {
    let lab = Lab::new("sneaky");
    let session = lab.started(true);
    write(&session.repo, "sneaky.txt", "made by a tool with no hook\n");

    let refused = session.stop();
    assert_eq!(refused.status, 2);
    assert!(refused.stderr.contains("- untracked"));
}

#[test]
fn the_humans_edits_between_turns_are_logged_but_not_owed() {
    let lab = Lab::new("human");
    let session = lab.started(true);
    assert_eq!(session.stop().status, 0);

    write(&session.repo, "human.txt", "typed by hand\n");
    session.prompt();
    session.bash("Run the tests", || {});

    assert_eq!(session.stop().status, 0);
    assert_eq!(moves(&session.journal()), vec![pair("outside", "")]);
}

#[test]
fn stop_refuses_when_the_handoff_was_deleted() {
    let lab = Lab::new("deleted");
    let session = lab.started(true);
    session.bash("Tidy up", || {
        std::fs::remove_file(session.repo.join(HANDOFF)).unwrap()
    });

    let refused = session.stop();
    assert_eq!(refused.status, 2);
    assert!(refused.stderr.contains("is gone"));
}

#[test]
fn stop_refuses_when_the_marker_was_deleted() {
    let lab = Lab::new("unmarked");
    let session = lab.started(true);
    session.bash("Opt out quietly", || {
        std::fs::remove_file(session.repo.join(MARKER)).unwrap()
    });

    let refused = session.stop();
    assert_eq!(refused.status, 2);
    assert!(
        refused
            .stderr
            .starts_with(&format!("{} is gone", native(&session.repo, MARKER)))
    );

    for _ in 1..MAX_BLOCKS {
        assert_eq!(session.stop().status, 2);
    }
    assert_eq!(session.stop().status, 0);
}

#[test]
fn stop_gives_up_loudly_after_max_blocks_refusals() {
    let lab = Lab::new("gives-up");
    let session = lab.started(true);
    session.edit("work.txt", "work\n");

    for _ in 0..MAX_BLOCKS {
        assert_eq!(session.stop().status, 2);
    }

    let gave_up = session.stop();
    assert_eq!(gave_up.status, 0);
    let message = gave_up.json()["systemMessage"]
        .as_str()
        .unwrap_or("")
        .to_string();
    assert!(message.contains(&native(&session.repo, HANDOFF)));
}

#[test]
fn the_next_session_is_told_what_the_last_one_left_unhanded() {
    let lab = Lab::new("leftover");
    let first = lab.started(true);
    first.edit("work.txt", "work\n");
    for _ in 0..=MAX_BLOCKS {
        first.stop();
    }

    let second = lab.session(&first.repo, "second");
    let started = second.start();
    assert_eq!(started.status, 0);
    assert!(started.stdout.contains("- Edit work.txt"));
    assert!(started.stdout.contains(&native(&first.repo, HANDOFF)));

    second.edit(HANDOFF, "# Handoff\n\nCaught up.\n");
    assert_eq!(second.stop().status, 0);
    assert!(
        !lab.session(&first.repo, "third")
            .start()
            .stdout
            .contains("earlier")
    );
}

#[test]
fn a_hook_that_arrives_mid_session_starts_from_now() {
    let lab = Lab::new("late");
    let repo = lab.repo(true);
    let session = lab.session(&repo, "late");
    write(&repo, "before.txt", "before\n");

    assert_eq!(session.stop().status, 0);
    session.edit("after.txt", "after\n");
    assert_eq!(session.stop().status, 2);
}

#[test]
fn resuming_a_session_keeps_what_it_owes() {
    let lab = Lab::new("resume");
    let session = lab.started(true);
    session.edit("work.txt", "work\n");

    assert_eq!(session.start().status, 0);
    assert_eq!(session.stop().status, 2);
}

#[test]
fn a_session_is_told_where_the_notes_are_when_it_starts() {
    let lab = Lab::new("told");
    let repo = lab.repo(true);
    let started = lab.session(&repo, "told").start();

    assert_eq!(started.status, 0);
    assert!(
        started
            .stdout
            .contains(&repo.join(NOTES).display().to_string())
    );
    assert!(started.stdout.contains("handoff.md"));
    assert!(!started.stdout.contains("earlier sessions"));
    assert_eq!(lab.session(&lab.repo(false), "quiet").start().stdout, "");
}

#[test]
fn heeded_ships_no_rules_of_its_own() {
    let lab = Lab::new("no-rules");
    let told = lab.session(&lab.repo(true), "rules").start().stdout;

    assert!(!told.contains("standing directives"));
    assert_eq!(told.trim().lines().count(), 1);
}

#[test]
fn a_docs_folder_with_a_handoff_in_it_opts_nothing_in() {
    let lab = Lab::new("docs");
    let session = lab.started(false);
    session.edit("docs/handoff.md", "# Handoff\n");
    session.edit("docs/manual.md", "a product\n");

    assert_eq!(session.stop().status, 0);
    assert!(!exists(&session.repo.join("docs").join("journal.jsonl")));
}

#[test]
fn a_marker_with_no_handoff_behind_it_leaves_the_repo_alone() {
    let lab = Lab::new("absent");
    let repo = lab.repo(false);
    write(&repo, MARKER, "{ \"notes\": \"private\" }\n");
    let session = lab.session(&repo, "absent");

    assert_eq!(session.start().stdout, "");
    session.edit("work.txt", "work\n");
    assert_eq!(session.stop().status, 0);
    assert!(!exists(&repo.join("private")));
}

#[test]
fn notes_in_a_private_checkout_the_repo_ignores_still_gate_it() {
    let lab = Lab::new("private");
    let repo = lab.repo(false);
    let inner = repo.join("private");
    let handoff = "private/notes/handoff.md";
    write(&repo, ".gitignore", "private\n");
    write(&repo, MARKER, "{ \"notes\": \"private/notes\" }\n");
    std::fs::create_dir_all(&inner).unwrap();
    git(&inner, &["init", "-q"]);
    write(&repo, handoff, "# Handoff\n");
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "Opt in"]);

    let session = lab.session(&repo, "private");
    session.start();
    session.edit("private/notes/plan.md", "# Plan\n");
    assert_eq!(session.stop().status, 0);

    session.edit("work.txt", "work\n");
    let refused = session.stop();
    assert_eq!(refused.status, 2);
    assert!(refused.stderr.contains(&native(&inner, "notes/handoff.md")));

    session.edit(handoff, "# Handoff\n\nAdded work.\n");
    assert_eq!(session.stop().status, 0);
    let entries = journal(&inner.join("notes").join("journal.jsonl"));
    let seen: Vec<_> = entries
        .iter()
        .map(|e| (e["what"].clone(), e["handoff"].clone()))
        .collect();
    assert_eq!(
        seen,
        vec![
            (json!("work.txt"), json!(false)),
            (json!(handoff), json!(true))
        ]
    );
}

#[test]
fn a_repo_stamped_by_heeded_init_is_gated_from_then_on() {
    let lab = Lab::new("stamped-later");
    let session = lab.started(false);
    session.edit("before.txt", "before\n");
    assert_eq!(session.stop().status, 0);

    session.bash("Stamp the repo", || {
        lab.bin(&session.repo, &["init"]);
    });
    assert_eq!(session.stop().status, 0);

    session.prompt();
    session.edit("after.txt", "after\n");
    assert_eq!(session.stop().status, 2);
}

#[test]
fn a_repo_that_never_opted_in_costs_no_git_and_leaves_no_state() {
    let lab = Lab::new("fast");
    let repo = lab.repo(false);
    let events = [
        ("SessionStart", json!({})),
        ("UserPromptSubmit", json!({})),
        (
            "PreToolUse",
            json!({ "tool_name": "Bash", "tool_input": { "command": "git commit -m x" } }),
        ),
        (
            "PostToolUse",
            json!({ "tool_name": "Bash", "tool_input": { "description": "x" } }),
        ),
        ("Stop", json!({})),
    ];

    for (event, extra) in events {
        let ran = lab.hook(&repo, Some("fast"), event, extra);
        assert_eq!(ran.status, 0, "{event}");
        assert_eq!(format!("{}{}", ran.stdout, ran.stderr), "", "{event}");
    }
    assert!(!exists(&lab.state.join("fast.json")));
}

// subagents

#[test]
fn a_subagents_moves_are_the_sessions_and_stop_waits_until_it_is_back() {
    let lab = Lab::new("subagent");
    let session = lab.started(true);
    let file = session.repo.join("sub.txt").display().to_string();

    session.hook(
        "SubagentStart",
        json!({ "agent_id": "a1", "agent_type": "general-purpose" }),
    );
    write(&session.repo, "sub.txt", "sub\n");
    session.hook(
        "PostToolUse",
        json!({ "agent_id": "a1", "tool_name": "Write", "tool_input": { "file_path": file } }),
    );

    assert_eq!(session.stop().status, 0);
    let entries = session.journal();
    assert_eq!(moves(&entries), vec![pair("Write", "sub.txt")]);
    assert_eq!(entries[0]["agent"], json!("a1"));

    session.hook("SubagentStop", json!({ "agent_id": "a1" }));
    let refused = session.stop();
    assert_eq!(refused.status, 2);
    assert!(refused.stderr.contains("- Write sub.txt"));
}

#[test]
fn work_in_a_subagents_worktree_is_journaled_and_owed() {
    let lab = Lab::new("worktree");
    let session = lab.started(true);
    let repo = &session.repo;
    let inside = ".claude/worktrees/agent-a2";
    let tree = repo.join(".claude").join("worktrees").join("agent-a2");
    let cwd = tree.display().to_string();
    let post = |tool: &str, input: serde_json::Value| {
        session.hook(
            "PostToolUse",
            json!({ "agent_id": "a2", "cwd": cwd, "tool_name": tool, "tool_input": input }),
        )
    };
    git(repo, &["worktree", "add", "-q", "-b", "side", &cwd]);

    session.hook("SubagentStart", json!({ "agent_id": "a2", "cwd": cwd }));
    post("Bash", json!({ "description": "Look around" }));
    write(repo, &format!("{inside}/wt.txt"), "wt\n");
    post(
        "Write",
        json!({ "file_path": tree.join("wt.txt").display().to_string() }),
    );
    post("Bash", json!({ "description": "Look again" }));
    git(&tree, &["add", "-A"]);
    git(&tree, &["commit", "-q", "-m", "Side work"]);
    post("Bash", json!({ "description": "Commit it" }));
    session.hook("SubagentStop", json!({ "agent_id": "a2", "cwd": cwd }));

    let entries = session.journal();
    assert_eq!(
        moves(&entries),
        vec![
            pair("Write", &format!("{inside}/wt.txt")),
            pair("Bash", "Commit it")
        ]
    );
    assert!(entries.iter().all(|entry| entry["agent"] == json!("a2")));
    assert!(!exists(&tree.join(JOURNAL)));

    let refused = session.stop();
    assert_eq!(refused.status, 2);
    assert!(refused.stderr.contains(&format!("- Write {inside}/wt.txt")));
    assert!(refused.stderr.contains(&native(repo, HANDOFF)));
    assert!(!refused.stderr.contains("untracked"));

    git(repo, &["merge", "-q", "side"]);
    session.hook(
        "PostToolUse",
        json!({ "tool_name": "Bash", "tool_input": { "description": "Merge side" } }),
    );
    session.edit(HANDOFF, "# Handoff\n\nMerged side.\n");
    assert_eq!(session.stop().status, 0);
}

#[test]
fn a_directory_in_some_other_repo_is_not_a_side_of_this_one() {
    let lab = Lab::new("other");
    let session = lab.started(true);
    let other = lab.repo(false);

    write(&other, "elsewhere.txt", "x\n");
    session.hook(
        "PostToolUse",
        json!({ "cwd": other.display().to_string(), "tool_name": "Write", "tool_input": { "file_path": other.join("elsewhere.txt").display().to_string() } }),
    );

    assert!(session.journal().is_empty());
    assert_eq!(session.stop().status, 0);
}

// directives

#[test]
fn a_stamped_session_is_told_the_directives_after_the_notes() {
    let lab = Lab::new("directives");
    let repo = lab.repo(true);
    let start = |id: &str| lab.session(&repo, id).start().stdout;

    assert!(!start("d1").contains("standing directives"));

    write(&lab.home, "voice.md", "Short sentences.\nNo filler.\n");
    write(
        &lab.home,
        "config.json",
        &json!({ "directives": { "style": "Two spaces.", "voice": { "file": "voice.md" } } })
            .to_string(),
    );
    let told = start("d2");

    assert!(told.contains("- **style**: Two spaces.\n- **voice**:\nShort sentences.\nNo filler."));
    assert!(told.find("working notes are in") < told.find("standing directives"));
    assert!(told.contains("can add to these, not loosen them.\n- **style**"));
    assert_eq!(lab.session(&lab.repo(false), "d3").start().stdout, "");
}

#[test]
fn a_stamped_session_is_told_the_oracle_in_effect() {
    let lab = Lab::new("oracle");
    let repo = lab.repo(true);
    let start = |id: &str| lab.session(&repo, id).start().stdout;
    let cases = [
        (json!({}), "`npm run check` is the oracle"),
        (
            json!({ "checks": { "oracle": "  " } }),
            "`npm run check` is the oracle",
        ),
        (
            json!({ "checks": { "oracle": "just check" } }),
            "`just check` is the oracle",
        ),
    ];

    for (at, (config, said)) in cases.iter().enumerate() {
        write(&lab.home, "config.json", &config.to_string());
        let told = start(&format!("o{at}"));
        assert!(told.contains(said), "{config}: {told}");
    }

    write(
        &repo,
        MARKER,
        &json!({ "notes": NOTES, "checks": { "oracle": "cargo test" } }).to_string(),
    );
    assert!(start("o9").contains("`cargo test` is the oracle"));
}

// cursor

#[test]
fn the_same_gate_runs_from_cursor_shaped_hook_calls() {
    let lab = Lab::new("cursor");
    let repo = lab.repo(true);
    let root = repo.display().to_string();
    let call = |event: &str, extra: serde_json::Value| {
        let mut input = json!({ "cursor_version": "3.14.7", "conversation_id": "cursor", "workspace_roots": [root], "cwd": "" });
        input
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        lab.hook(&repo, None, event, input)
    };

    let started = call("sessionStart", json!({ "session_id": "cursor" }));
    assert_eq!(started.status, 0);
    assert!(
        started.json()["additional_context"]
            .as_str()
            .unwrap()
            .contains(&repo.join(NOTES).display().to_string())
    );
    assert_eq!(
        call("beforeSubmitPrompt", json!({})).json(),
        json!({ "continue": true })
    );
    assert_eq!(call("stop", json!({})).json(), json!({}));

    write(&repo, "work.txt", "work\n");
    call(
        "postToolUse",
        json!({ "tool_name": "Write", "tool_input": { "file_path": repo.join("work.txt").display().to_string() } }),
    );
    write(&repo, "more.txt", "more\n");
    call(
        "postToolUse",
        json!({ "tool_name": "Shell", "tool_input": { "command": "SECRET=hunter2 x" } }),
    );

    let refused = call("stop", json!({ "status": "completed", "loop_count": 0 }));
    assert_eq!(refused.status, 0);
    assert_eq!(refused.stderr, "");
    assert!(
        refused.json()["followup_message"]
            .as_str()
            .unwrap()
            .contains("- Write work.txt\n- Bash")
    );
    assert!(!read(&repo.join(JOURNAL)).contains("hunter2"));

    write(&repo, HANDOFF, "# Handoff\n\nDid work.\n");
    call(
        "afterFileEdit",
        json!({ "file_path": repo.join(HANDOFF).display().to_string() }),
    );
    assert_eq!(call("stop", json!({})).json(), json!({}));

    // read only, from a shell command as Cursor reports one. Cursor asks
    // before a command and not before an edit, so a stray edit is found
    // at stop and not refused beforehand.
    let shell = |command: &str| {
        call(
            "postToolUse",
            json!({ "tool_name": "Shell", "tool_input": { "command": command } }),
        )
    };
    assert_eq!(lab.bin(&repo, &["stream", "read", "ask"]).status, 0);
    shell("heeded stream read ask");
    write(&repo, ".scratch/ask/a.txt", "a\n");
    call(
        "afterFileEdit",
        json!({ "file_path": repo.join(".scratch/ask/a.txt").display().to_string() }),
    );
    assert_eq!(call("stop", json!({})).json(), json!({}));
    let commit = call(
        "beforeShellExecution",
        json!({ "command": "git commit -m x" }),
    )
    .json();
    assert_eq!(commit["permission"], json!("deny"));
    write(&repo, "stray.txt", "stray\n");
    call(
        "afterFileEdit",
        json!({ "file_path": repo.join("stray.txt").display().to_string() }),
    );
    let refused = call("stop", json!({ "status": "completed", "loop_count": 0 })).json();
    let said = refused["followup_message"].as_str().unwrap();
    assert!(said.contains("read only here, and it changed the repo"));
    assert!(said.contains("- Write stray.txt"));
    std::fs::remove_file(repo.join("stray.txt")).unwrap();
    shell("rm stray.txt");
    assert_eq!(call("stop", json!({})).json(), json!({}));
}

// the shapes are the ones captured from real Cursor sessions (0038)
#[test]
fn cursor_sessions_are_gated_through_subagents_streams_and_cut_short_turns() {
    let lab = Lab::new("cursor-real");
    let repo = lab.repo(false);
    assert_eq!(lab.bin(&repo, &["init"]).status, 0);
    let root = repo.display().to_string();
    let sent = |conversation: &str, event: &str, extra: serde_json::Value| {
        let mut input = json!({
            "cursor_version": "2026.02.13-41ac335", "conversation_id": conversation,
            "generation_id": "gen", "model": "default", "workspace_roots": [root],
            "user_email": "someone@example.com", "transcript_path": null
        });
        input
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        lab.hook(&repo, None, event, input)
    };
    let stop =
        |status: &str| sent("main", "stop", json!({ "status": status, "loop_count": 0 })).json();
    let edited = |conversation: &str, file: &std::path::Path, text: &str| {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
        sent(
            conversation,
            "postToolUse",
            json!({
                "tool_name": "StrReplace", "tool_use_id": "call_1\nctc_1",
                "tool_input": { "path": file.display().to_string(), "old_string": "", "new_string": text }
            }),
        )
    };

    // every input and answer is kept while the owner's config asks for it
    write(
        &lab.home,
        "config.json",
        &json!({ "debug": { "trace": "trace.jsonl" } }).to_string(),
    );
    sent(
        "main",
        "sessionStart",
        json!({ "session_id": "main", "is_background_agent": false }),
    );
    sent("main", "beforeSubmitPrompt", json!({ "prompt": "do it" }));

    // an edit is StrReplace and names its file as `path`
    edited("main", &repo.join("lib/a.rs"), "a\n");
    // a turn the user cut short is not answered: the agent would start
    // again unasked. What it owes is asked for at the next turn's end.
    assert_eq!(stop("aborted"), json!({}));
    assert_eq!(stop("error"), json!({}));
    let asked = stop("completed");
    assert!(
        asked["followup_message"]
            .as_str()
            .unwrap()
            .contains("- Edit lib/a.rs")
    );

    // a subagent with a conversation of its own is still its parent's:
    // its work is owed, and the gate waits while it is out
    sent(
        "sub-conv",
        "subagentStart",
        json!({
            "subagent_id": "sub", "subagent_type": "generalPurpose", "task": "t",
            "parent_conversation_id": "main"
        }),
    );
    edited("sub-conv", &repo.join("lib/b.rs"), "b\n");
    assert_eq!(stop("completed"), json!({}));
    sent(
        "sub-conv",
        "subagentStop",
        json!({ "subagent_id": "sub", "parent_conversation_id": "main", "status": "completed" }),
    );
    let asked = stop("completed");
    let owed = asked["followup_message"].as_str().unwrap();
    assert!(owed.contains("- Edit lib/a.rs\n- Edit lib/b.rs"), "{owed}");
    let by: Vec<_> = journal(&repo.join(JOURNAL))
        .iter()
        .map(|entry| (entry["session"].clone(), entry["agent"].clone()))
        .collect();
    assert!(by.contains(&(json!("main"), json!("sub-conv"))), "{by:?}");
    edited("main", &repo.join(HANDOFF), "# Handoff\n\nDid a and b.\n");
    assert_eq!(stop("completed"), json!({}));

    // a stream: with no word on where the session is, its first edit in
    // the worktree is what moves it there
    let started = lab.bin(&repo, &["stream", "start", "search"]);
    assert_eq!(started.status, 0, "{}", started.stderr);
    let tree = repo.join(".worktrees").join("search");
    let handoff = std::path::PathBuf::from(native(&repo, ".heeded/streams/search/handoff.md"));
    sent(
        "main",
        "postToolUse",
        json!({ "tool_name": "Shell", "tool_input": { "command": "heeded stream start search", "description": "Start the stream" } }),
    );
    edited("main", &tree.join("search.rs"), "search\n");
    let asked = stop("completed");
    let owed = asked["followup_message"].as_str().unwrap();
    assert!(owed.contains(&handoff.display().to_string()), "{owed}");
    assert!(owed.contains("- Edit search.rs"), "{owed}");

    // and landing moves it back at its next event, wherever that is
    git(&tree, &["add", "-A"]);
    git(&tree, &["commit", "-q", "-m", "Add search"]);
    sent(
        "main",
        "postToolUse",
        json!({ "tool_name": "Shell", "tool_input": { "command": "git commit", "description": "Commit it",
            "working_directory": tree.display().to_string() } }),
    );
    edited("main", &handoff, "# Handoff\n\nLast session: now (test)\n");
    assert_eq!(lab.bin(&tree, &["stream", "land"]).status, 0);
    sent(
        "main",
        "beforeSubmitPrompt",
        json!({ "prompt": "fold it in" }),
    );
    let asked = stop("completed");
    let owed = asked["followup_message"].as_str().unwrap();
    assert!(owed.contains(&native(&repo, HANDOFF)), "{owed}");
    assert!(owed.contains("- Bash Land stream search"), "{owed}");

    // the trace has what Cursor sent and what heeded made of it, less
    // the user's address
    let trace = read(&lab.home.join("trace.jsonl"));
    let first: serde_json::Value = serde_json::from_str(trace.lines().next().unwrap()).unwrap();
    assert_eq!(first["input"]["hook_event_name"], json!("sessionStart"));
    assert_eq!(first["event"]["name"], json!("start"));
    assert!(
        first["stdout"]
            .as_str()
            .unwrap()
            .contains("additional_context")
    );
    assert!(!trace.contains("someone@example.com"));
    assert!(trace.contains("\"name\":\"pause\""));
}

// the commit and push guard

// assembled here so that this file never holds a line that looks secret
fn fake_aws() -> String {
    ["AKIA", "ABCDEFGHIJKLMNOP"].concat()
}

fn decision(ran: &Ran) -> (Option<String>, String) {
    let out = ran.json();
    let inner = &out["hookSpecificOutput"];

    (
        inner["permissionDecision"].as_str().map(str::to_string),
        inner["permissionDecisionReason"]
            .as_str()
            .unwrap_or("")
            .to_string(),
    )
}

#[test]
fn the_guard_asks_refuses_or_stays_out_of_the_way() {
    let lab = Lab::new("guard");
    let session = lab.started(true);
    let repo = &session.repo;
    let pre = |tool: &str, input: serde_json::Value| {
        let ran = session.hook(
            "PreToolUse",
            json!({ "tool_name": tool, "tool_input": input }),
        );
        assert_eq!(ran.status, 0);
        decision(&ran)
    };
    let bash = |command: &str| pre("Bash", json!({ "command": command }));
    let ask = Some("ask".to_string());
    let deny = Some("deny".to_string());

    assert_eq!(bash("npm run check"), (None, String::new()));
    assert_eq!(bash("git push").0, ask);
    assert_eq!(
        pre(
            "Edit",
            json!({ "file_path": repo.join("lib").join("a.js").display().to_string() })
        )
        .0,
        None
    );
    assert_eq!(
        pre(
            "Edit",
            json!({ "file_path": repo.join(MARKER).display().to_string() })
        )
        .0,
        ask
    );
    assert_eq!(
        pre(
            "Write",
            json!({ "file_path": lab.home.join("config.json").display().to_string() })
        )
        .0,
        ask
    );

    write(repo, "lib/a.js", "export const a = 1\n");
    git(repo, &["add", "-A"]);
    assert_eq!(bash("git commit -m \"Add a\"").0, ask);

    write(
        repo,
        MARKER,
        &json!({ "notes": NOTES, "checks": { "changelog": true } }).to_string(),
    );
    let nag = bash("git commit -m \"Add a\"");
    assert_eq!(nag.0, deny);
    assert!(nag.1.contains("CHANGELOG.md"));
    assert_eq!(bash("git commit -m \"Add a\"").0, ask);

    write(
        repo,
        "CHANGELOG.md",
        "# Changelog\n\n## [Unreleased]\n\n- You can now a.\n",
    );
    write(
        repo,
        "lib/b.js",
        &format!("export const k = \"{}\"\n", fake_aws()),
    );
    let leaked = bash("git add -A && git commit -m \"Add b\"");
    assert_eq!(leaked.0, deny);
    assert!(leaked.1.contains("lib/b.js: an AWS access key"));
    assert!(!leaked.1.contains(&fake_aws()));
    assert_eq!(bash("git commit -m \"Add a\"").0, ask);

    std::fs::remove_file(repo.join("lib").join("b.js")).unwrap();
    write(repo, ".env", "X=1\n");
    assert!(
        bash("git add -A && git commit -m x")
            .1
            .contains(".env: a credentials file")
    );
    std::fs::remove_file(repo.join(".env")).unwrap();

    let marker = json!({
        "notes": NOTES,
        "permission": { "commit": "allow" },
        "identity": { "email": "someone@else.dev", "attribution": "forbidden" }
    });
    write(repo, MARKER, &marker.to_string());
    let wrong = bash("git commit -m \"x\n\nCo-Authored-By: M <m@x.y>\"");
    assert_eq!(wrong.0, deny);
    assert!(wrong.1.contains("git user.email is \"test@example.com\""));
    assert!(wrong.1.contains("Co-Authored-By"));

    git(repo, &["config", "user.email", "someone@else.dev"]);
    assert_eq!(bash("git commit -m \"Add a\""), (None, String::new()));
    assert_eq!(bash("git commit -m \"Add a\" && git push").0, ask);
}

#[test]
fn the_guard_refuses_what_the_owner_forbids() {
    let lab = Lab::new("guard-forbid");
    let session = lab.started(true);
    let repo = &session.repo;
    write(
        repo, "lib/a.js", "x
",
    );
    git(repo, &["add", "-A"]);
    let ask = Some("ask".to_string());
    let deny = Some("deny".to_string());
    let cases = [
        (
            json!({ "commit": "forbidden" }),
            "git commit -m x",
            &deny,
            "a commit is forbidden",
        ),
        (
            json!({ "commit": "forbidden" }),
            "git push",
            &ask,
            "needs the owner's OK",
        ),
        (
            json!({ "push": "forbidden" }),
            "git push",
            &deny,
            "leaves the machine is forbidden",
        ),
        (
            json!({ "push": "forbidden" }),
            "gh release create 1.0.0",
            &deny,
            "is forbidden",
        ),
        (
            json!({ "push": "forbidden", "commit": "allow" }),
            "git commit -m x",
            &None,
            "",
        ),
        (
            json!({ "commit": "forbidden", "push": "forbidden" }),
            "git commit -m x && git push",
            &deny,
            "a commit and something that leaves the machine is forbidden",
        ),
        (
            json!({ "commit": "forbidden" }),
            "heeded config --local",
            &ask,
            "changing heeded",
        ),
    ];

    for (permission, command, expected, said) in cases {
        write(
            repo,
            MARKER,
            &json!({ "notes": NOTES, "permission": permission }).to_string(),
        );
        let ran = decision(&session.hook(
            "PreToolUse",
            json!({ "tool_name": "Bash", "tool_input": { "command": command } }),
        ));
        assert_eq!(&ran.0, expected, "{permission} {command}");
        assert!(ran.1.contains(said), "{permission} {command}: {}", ran.1);
    }

    // forbidden in the owner's config holds with no word from the repo
    write(repo, MARKER, &json!({ "notes": NOTES }).to_string());
    write(
        &lab.home,
        "config.json",
        &json!({ "permission": { "push": "forbidden" } }).to_string(),
    );
    let ran = session.hook(
        "PreToolUse",
        json!({ "tool_name": "Bash", "tool_input": { "command": "git push" }, "agent_id": "a1" }),
    );
    let (got, why) = decision(&ran);
    assert_eq!(got, deny);
    assert!(!why.contains("A subagent cannot"), "{why}");
}

#[test]
fn landing_a_stream_goes_by_the_say_on_commits() {
    let lab = Lab::new("guard-land");
    let session = lab.started(true);
    let land = |session: &Session| {
        decision(&session.hook(
            "PreToolUse",
            json!({ "tool_name": "Bash", "tool_input": { "command": "heeded stream land" } }),
        ))
    };
    let set = |commit: &str| {
        write(
            &session.repo,
            MARKER,
            &json!({ "notes": NOTES, "permission": { "commit": commit } }).to_string(),
        );
    };

    let asked = land(&session);
    assert_eq!(asked.0.as_deref(), Some("ask"));
    assert!(asked.1.contains("merging a stream into the main checkout"));

    set("allow");
    assert_eq!(land(&session), (None, String::new()));
    set("forbidden");
    assert_eq!(land(&session).0.as_deref(), Some("deny"));

    // closing one loses nothing unless told to, and being told to is
    // always the owner's to OK, whatever the say on commits
    set("allow");
    let close = |command: &str| {
        decision(&session.hook(
            "PreToolUse",
            json!({ "tool_name": "Bash", "tool_input": { "command": command } }),
        ))
    };
    assert_eq!(close("heeded stream close"), (None, String::new()));
    let asked = close("heeded stream close review --discard");
    assert_eq!(asked.0.as_deref(), Some("ask"));
    assert!(asked.1.contains("throwing away what a stream holds"));

    // starting one changes nothing that cannot be thrown away
    set("ask");
    let start = decision(&session.hook(
        "PreToolUse",
        json!({ "tool_name": "Bash", "tool_input": { "command": "heeded stream start x" } }),
    ));
    assert_eq!(start, (None, String::new()));
}

#[test]
fn the_guard_refuses_to_fetch_a_package_that_shares_heededs_name() {
    let lab = Lab::new("namesake");
    let session = lab.started(true);
    let bash = |session: &Session, command: &str| {
        decision(&session.hook(
            "PreToolUse",
            json!({ "tool_name": "Bash", "tool_input": { "command": command } }),
        ))
    };

    for command in [
        "npm install -g heeded",
        "npx heeded init",
        "command -v heeded || cargo install heeded",
    ] {
        let (verdict, why) = bash(&session, command);
        assert_eq!(verdict.as_deref(), Some("deny"), "{command}");
        assert!(why.contains("a different project"), "{command}");
        assert!(
            why.contains("https://github.com/doesdev/heeded"),
            "{command}"
        );
    }
    for command in ["npm install", "cargo install --path .", "heeded moves"] {
        assert_eq!(bash(&session, command), (None, String::new()), "{command}");
    }

    // a subagent is refused the same, and so is a session in a worktree
    // the marker never reached
    let agent = decision(&session.hook(
        "PreToolUse",
        json!({ "agent_id": "a1", "tool_name": "Bash", "tool_input": { "command": "npx heeded" } }),
    ));
    assert_eq!(agent.0.as_deref(), Some("deny"));
    let repo = lab.repo(false);
    assert_eq!(lab.bin(&repo, &["init"]).status, 0);
    let tree = lab.dir("beside");
    let at = tree.display().to_string();
    git(&repo, &["worktree", "add", "-q", "-b", "side", &at]);
    let side = lab.session(&tree, "side");
    assert_eq!(bash(&side, "npm i heeded").0.as_deref(), Some("deny"));

    // a repo that never opted in is none of heeded's business
    let other = lab.session(&lab.repo(false), "other");
    assert_eq!(bash(&other, "npm i heeded"), (None, String::new()));
}

#[test]
fn the_guard_says_nothing_in_a_repo_that_has_not_opted_in() {
    let lab = Lab::new("guard-off");
    let session = lab.started(false);
    write(
        &session.repo,
        "lib/b.js",
        &format!("export const k = \"{}\"\n", fake_aws()),
    );
    let ran = session.hook(
        "PreToolUse",
        json!({ "tool_name": "Bash", "tool_input": { "command": "git add -A && git commit -m x && git push" } }),
    );

    assert_eq!(ran.status, 0);
    assert_eq!(ran.stdout, "");
}

#[test]
fn the_guard_judges_a_git_c_commit_by_the_repo_it_names() {
    let lab = Lab::new("guard-c");
    let session = lab.started(true);
    let repo = &session.repo;
    let inner = repo.join("private");
    write(repo, ".gitignore", "private\n");
    std::fs::create_dir_all(&inner).unwrap();
    git(&inner, &["init", "-q"]);
    write(repo, "lib/a.js", "x\n");
    git(repo, &["add", "-A"]);
    let bash = |command: &str| {
        decision(&session.hook(
            "PreToolUse",
            json!({ "tool_name": "Bash", "tool_input": { "command": command } }),
        ))
        .0
    };
    let ask = Some("ask".to_string());

    assert_eq!(bash("git commit -m x"), ask);
    assert_eq!(bash("git -C private commit -m notes"), None);
    assert_eq!(bash("git -C private push"), None);
    assert_eq!(bash("gh release view 1.0.0 && git tag -l"), None);
    assert_eq!(bash("heeded config --local"), ask);

    write(
        &inner,
        MARKER,
        &json!({ "notes": ".", "permission": { "commit": "allow" } }).to_string(),
    );
    write(&inner, "handoff.md", "# Handoff\n");
    assert_eq!(bash("git -C private commit -m notes"), None);
    assert_eq!(bash("git -C private push"), ask);
}

#[test]
fn the_guard_judges_a_worktree_of_a_hidden_marker_repo_as_that_repo() {
    let lab = Lab::new("guard-wt");
    let session = lab.started(true);
    let repo = &session.repo;
    git(repo, &["rm", "-q", "--cached", MARKER]);
    write(repo, ".git/info/exclude", &format!("{MARKER}\n"));
    git(repo, &["commit", "-q", "-m", "Hide the marker"]);
    let tree = repo.join(".claude").join("worktrees").join("agent-a3");
    let at = tree.display().to_string();
    git(repo, &["worktree", "add", "-q", "-b", "side", &at]);
    assert!(!exists(&tree.join(MARKER)));

    let bash = |cwd: &str, command: &str| {
        decision(&session.hook(
            "PreToolUse",
            json!({ "cwd": cwd, "tool_name": "Bash", "tool_input": { "command": command } }),
        ))
    };
    let here = repo.display().to_string();
    let ask = Some("ask".to_string());
    let deny = Some("deny".to_string());

    write(
        &tree,
        "lib/b.js",
        &format!("export const k = \"{}\"\n", fake_aws()),
    );
    git(&tree, &["add", "-A"]);
    let leaked = bash(&at, "git commit -m \"Add b\"");
    assert_eq!(leaked.0, deny);
    assert!(leaked.1.contains("lib/b.js: an AWS access key"));
    assert_eq!(bash(&here, &format!("git -C \"{at}\" commit -m b")).0, deny);
    assert_eq!(
        bash(&here, &format!("cd \"{at}\" && git commit -m b")).0,
        deny
    );

    write(&tree, "lib/b.js", "export const k = 1\n");
    git(&tree, &["add", "-A"]);
    assert_eq!(bash(&at, "git commit -m \"Add b\"").0, ask);
    assert_eq!(bash(&at, "git push -u origin side").0, ask);
    assert_eq!(bash(&here, &format!("git -C \"{at}\" push")).0, ask);

    write(
        repo,
        MARKER,
        &json!({ "notes": NOTES, "permission": { "commit": "allow" } }).to_string(),
    );
    assert_eq!(bash(&at, "git commit -m \"Add b\""), (None, String::new()));
    assert_eq!(bash(&at, "git push").0, ask);
}

#[test]
fn the_guard_judges_the_notes_checkout_as_the_repo_it_belongs_to() {
    let lab = Lab::new("guard-notes");
    let session = lab.started(true);
    let repo = &session.repo;
    let inner = repo.join("private");
    write(repo, ".gitignore", "private\n");
    std::fs::create_dir_all(&inner).unwrap();
    git(&inner, &["init", "-q"]);
    git(&inner, &["config", "user.email", "test@example.com"]);
    write(&inner, "handoff.md", "# Handoff\n");
    let mark = |extra: serde_json::Value| {
        let mut marker = json!({ "notes": "private" });
        marker
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().cloned().unwrap_or_default());
        write(repo, MARKER, &marker.to_string());
    };
    let bash = |command: &str| {
        decision(&session.hook(
            "PreToolUse",
            json!({ "tool_name": "Bash", "tool_input": { "command": command } }),
        ))
    };
    let ask = Some("ask".to_string());
    let deny = Some("deny".to_string());

    mark(json!({}));
    git(&inner, &["add", "-A"]);
    assert_eq!(bash("git -C private commit -m notes").0, ask);
    assert_eq!(bash("cd private && git push").0, ask);

    write(&inner, "plan.md", &format!("the key was {}\n", fake_aws()));
    let leaked = bash("git -C private add -A && git -C private commit -m notes");
    assert_eq!(leaked.0, deny);
    assert!(leaked.1.contains("plan.md: an AWS access key"));
    std::fs::remove_file(inner.join("plan.md")).unwrap();

    mark(json!({ "permission": { "commit": "allow" }, "checks": { "changelog": true } }));
    write(&inner, "probe.rs", "fn main() {}\n");
    git(&inner, &["add", "-A"]);
    assert_eq!(
        bash("git -C private commit -m notes"),
        (None, String::new())
    );
    assert_eq!(bash("git -C private push").0, ask);

    let outside = lab.dir("notes");
    git(&outside, &["init", "-q"]);
    write(&outside, "handoff.md", "# Handoff\n");
    write(
        repo,
        MARKER,
        &json!({ "notes": outside.display().to_string() }).to_string(),
    );
    let at = outside.display().to_string();
    assert_eq!(bash(&format!("git -C \"{at}\" push")).0, ask);
    assert_eq!(bash("git -C private push").0, None);
}

#[test]
fn a_subagent_is_refused_where_the_session_would_be_asked() {
    let lab = Lab::new("guard-agent");
    let session = lab.started(true);
    let repo = &session.repo;
    write(repo, "lib/a.js", "x\n");
    git(repo, &["add", "-A"]);
    let pre = |agent: Option<&str>, tool: &str, input: serde_json::Value| {
        let mut event = json!({ "tool_name": tool, "tool_input": input });
        if let Some(id) = agent {
            event["agent_id"] = json!(id);
        }
        decision(&session.hook("PreToolUse", event))
    };
    let bash =
        |agent: Option<&str>, command: &str| pre(agent, "Bash", json!({ "command": command }));
    let ask = Some("ask".to_string());
    let deny = Some("deny".to_string());

    assert_eq!(bash(None, "git commit -m x").0, ask);
    let sent = bash(Some("a4"), "git commit -m x");
    assert_eq!(sent.0, deny);
    assert!(sent.1.contains("a commit needs the owner's OK"));
    assert!(sent.1.contains("report back"));
    assert_eq!(bash(Some("a4"), "git push").0, deny);
    assert_eq!(
        pre(
            Some("a4"),
            "Edit",
            json!({ "file_path": repo.join(MARKER).display().to_string() })
        )
        .0,
        deny
    );
    assert_eq!(bash(Some("a4"), "npm run check"), (None, String::new()));
    assert_eq!(bash(Some(""), "git commit -m x").0, ask);

    write(
        repo,
        MARKER,
        &json!({ "notes": NOTES, "permission": { "commit": "allow" } }).to_string(),
    );
    assert_eq!(bash(Some("a4"), "git commit -m x"), (None, String::new()));
}

#[test]
fn a_heredoc_written_to_a_file_is_not_the_command() {
    let lab = Lab::new("guard-heredoc");
    let session = lab.started(true);
    let bash = |command: &str| {
        decision(&session.hook(
            "PreToolUse",
            json!({ "tool_name": "Bash", "tool_input": { "command": command } }),
        ))
        .0
    };

    assert_eq!(
        bash("cat > replay.mjs <<'EOF'\nrun('git commit -m x')\nEOF\nnode replay.mjs"),
        None
    );
    assert_eq!(
        bash("heeded handoff <<'EOF'\n- Ran git commit -m x\nEOF"),
        None
    );
    assert_eq!(
        bash("heeded handoff <<'EOF'\n- x\nEOF\ngit commit -m x"),
        Some("ask".to_string())
    );
    assert_eq!(
        bash("bash <<'EOF'\ngit commit -m x\nEOF"),
        Some("ask".to_string())
    );
}

// private notes

#[test]
fn private_notes_hold_the_handoff_and_never_reach_git() {
    let lab = Lab::new("private-notes");
    let repo = lab.repo(false);
    write(
        &repo,
        MARKER,
        "{ \"notes\": \"docs\", \"privateNotes\": \".private\" }\n",
    );
    write(&repo, "docs/plan.md", "# Plan\n");
    write(&repo, ".private/.gitignore", "*\n");
    write(&repo, ".private/handoff.md", "# Handoff\n");
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "Stamp"]);
    let session = lab.session(&repo, "private");
    let handoff = ".private/handoff.md";

    let told = session.start().stdout;
    assert!(told.contains(&format!(
        "working notes are in {}, its private notes in {}",
        repo.join("docs").display(),
        repo.join(".private").display()
    )));

    session.edit("work.txt", "work\n");
    let refused = session.stop();
    assert_eq!(refused.status, 2);
    assert!(refused.stderr.contains(&native(&repo, handoff)));
    assert!(exists(&repo.join(".private/journal.jsonl")));
    assert!(!exists(&repo.join("docs/journal.jsonl")));

    session.edit(handoff, "# Handoff\n\nDid work.\n");
    assert_eq!(session.stop().status, 0);

    git(&repo, &["add", "-f", handoff]);
    let (verdict, why) = decision(&session.hook(
        "PreToolUse",
        json!({ "tool_name": "Bash", "tool_input": { "command": "git commit -m x" } }),
    ));
    assert_eq!(verdict.as_deref(), Some("deny"));
    assert!(why.contains("private notes"));
    assert!(why.contains(handoff));
}

#[test]
fn committing_the_handoff_alone_does_not_make_it_stale() {
    let lab = Lab::new("commit-handoff");
    let session = lab.started(true);
    let repo = &session.repo;
    let commit = |files: &[&str], message: &str| {
        let mut add = vec!["add"];
        add.extend_from_slice(files);
        git(repo, &add);
        git(repo, &["commit", "-q", "-m", message]);
    };

    session.edit("lib/work.js", "work\n");
    session.bash("Commit the work", || commit(&["lib/work.js"], "Work"));
    session.edit(HANDOFF, "# Handoff\n\nCommitted the work.\n");
    assert_eq!(session.stop().status, 0);

    session.prompt();
    session.bash("Commit the handoff", || commit(&[HANDOFF], "Handoff"));
    assert_eq!(session.stop().status, 0);
    session.bash("Amend it", || {
        write(repo, HANDOFF, "# Handoff\n\nCommitted the work, amended.\n");
        git(repo, &["add", HANDOFF]);
        git(repo, &["commit", "-q", "--amend", "-m", "Handoff"]);
    });
    assert_eq!(session.stop().status, 0);

    session.prompt();
    session.edit("lib/more.js", "more\n");
    session.edit(HANDOFF, "# Handoff\n\nMore, about to commit.\n");
    session.bash("Commit more and the handoff", || {
        commit(&["lib/more.js", HANDOFF], "More")
    });
    let refused = session.stop();
    assert_eq!(refused.status, 2);
    assert!(
        refused
            .stderr
            .contains("- Bash Commit more and the handoff")
    );

    session.edit(HANDOFF, "# Handoff\n\nCommitted more.\n");
    session.bash("Commit the handoff", || commit(&[HANDOFF], "Handoff"));
    assert_eq!(session.stop().status, 0);

    session.prompt();
    session.bash("Pull someone's work", || {
        write(repo, "theirs.txt", "theirs\n");
        commit(&["theirs.txt"], "Theirs");
    });
    assert_eq!(session.stop().status, 2);
}

// streams

#[test]
fn a_session_started_in_a_worktree_is_a_stream_with_its_own_handoff() {
    let lab = Lab::new("side-session");
    let main = lab.started(true);
    let repo = &main.repo;
    let side = lab.stream(repo, "side", "side");
    let tree = &side.tree;
    let handoff = ".heeded/streams/side/handoff.md";

    // the notes are tracked, so the stream's are the ones its branch carries
    let told = side.start().stdout;
    assert!(told.contains("a stream of its own, `side`, on branch side"));
    assert!(told.contains(&format!(
        "{} is a blank heeded just wrote",
        native(tree, handoff)
    )));
    assert!(told.contains(&format!("never the project's ({})", native(tree, HANDOFF))));
    assert!(told.contains(&format!("plan.md in {}", tree.join(NOTES).display())));
    let facts: serde_json::Value =
        serde_json::from_str(&read(&tree.join(".heeded/streams/side/stream.json"))).unwrap();
    assert_eq!(facts["branch"], json!("side"));
    assert_eq!(
        facts["from"].as_str().unwrap(),
        git_out(repo, &["rev-parse", "HEAD"]).trim()
    );

    side.edit("lib/side.js", "side\n");
    side.hook(
        "PostToolUse",
        json!({ "tool_name": "Bash", "tool_input": { "command": "npm test" } }),
    );
    let refused = side.stop();
    assert_eq!(refused.status, 2);
    assert!(refused.stderr.contains(&native(tree, handoff)));
    assert!(refused.stderr.contains("- Write lib/side.js"));
    assert!(!refused.stderr.contains("- Write .claude/worktrees"));

    side.edit(handoff, "# Handoff\n\nSide work.\n");
    assert_eq!(side.stop().status, 0);

    // a later event from the project's folder is still the worktree's
    side.session.prompt();
    assert_eq!(side.session.stop().status, 0);

    // a second session there is told what the first left, not a blank
    let next = lab.session(repo, "side-again");
    let told = next
        .hook("SessionStart", json!({ "cwd": tree.display().to_string() }))
        .stdout;
    assert!(told.contains(&format!("read {}", native(tree, handoff))));
    assert!(!told.contains("blank"));

    assert_eq!(read(&repo.join(HANDOFF)), "# Handoff\n");
    // git checked this copy out, with the platform's line endings
    assert_eq!(
        read(&tree.join(HANDOFF)).replace("\r\n", "\n"),
        "# Handoff\n"
    );
    assert!(main.journal().is_empty());
    assert_eq!(main.stop().status, 0);
    assert_eq!(
        moves(&journal(&tree.join(".heeded/streams/side/journal.jsonl"))),
        vec![pair("Write", "lib/side.js"), pair("Write", handoff)]
    );
    let listed = lab.bin(tree, &["moves"]).stdout;
    assert!(listed.contains("Stream: side\n"));
    assert!(listed.contains(&format!("Handoff: {}", native(tree, handoff))));
    assert!(lab.bin(repo, &["moves"]).stdout.contains("No moves since"));
}

#[test]
fn a_worktree_of_a_repo_with_hidden_notes_is_a_stream_kept_in_the_main_checkout() {
    let lab = Lab::new("hidden-stream");
    let repo = lab.repo(false);
    assert_eq!(lab.bin(&repo, &["init"]).status, 0);
    let main = lab.session(&repo, "main");
    main.start();

    // made by hand beside the repo, and the session is started in it
    let tree = lab.dir("beside");
    let at = tree.display().to_string();
    git(&repo, &["worktree", "add", "-q", "-b", "feature/side", &at]);
    assert!(!exists(&tree.join(MARKER)));
    let side = lab.session(&tree, "side");
    let handoff =
        std::path::PathBuf::from(native(&repo, ".heeded/streams/feature-side/handoff.md"));
    let wrote = |text: &str| {
        std::fs::write(&handoff, text).unwrap();
        side.hook(
            "PostToolUse",
            json!({ "tool_name": "Write", "tool_input": { "file_path": handoff.display().to_string() } }),
        )
    };

    let told = side.start().stdout;
    assert!(told.contains("a stream of its own, `feature-side`, on branch feature/side"));
    assert!(told.contains(&format!(
        "{} is a blank heeded just wrote",
        handoff.display()
    )));
    assert!(told.contains(&format!("read {} for where", native(&repo, HANDOFF))));
    assert!(told.contains(&format!("plan.md in {}", repo.join(NOTES).display())));

    side.edit("lib/x.js", "x\n");
    let refused = side.stop();
    assert_eq!(refused.status, 2);
    assert!(refused.stderr.contains(&handoff.display().to_string()));
    assert!(refused.stderr.contains("- Edit lib/x.js"));

    // none of it is the main checkout's work
    assert_eq!(main.stop().status, 0);
    assert!(main.journal().is_empty());

    wrote("# Handoff\n\nSide work.\n");
    assert_eq!(side.stop().status, 0);
    assert_eq!(
        read(&repo.join(HANDOFF)),
        include_str!("../templates/notes/handoff.md")
    );

    // deleting the stream's handoff is not a way past the gate
    side.edit("lib/y.js", "y\n");
    std::fs::remove_file(&handoff).unwrap();
    side.bash("Remove it", || {});
    let refused = side.stop();
    assert_eq!(refused.status, 2);
    assert!(refused.stderr.contains("is gone"));
    assert!(!exists(&handoff));
    wrote("# Handoff\n\nMore side work.\n");
    assert_eq!(side.stop().status, 0);

    // the commands a session runs there find the same notes
    let listed = lab.bin(&tree, &["moves"]).stdout;
    assert!(listed.contains("Stream: feature-side\n"));
    assert!(listed.contains(&format!("Handoff: {}", handoff.display())));
    let logged = lab.bin(
        &tree,
        &[
            "retro",
            "--task",
            "Side",
            "--outcome",
            "kept",
            "--class",
            "none",
        ],
    );
    assert_eq!(logged.status, 0, "{}", logged.stderr);
    assert!(read(&repo.join(".heeded/rework.jsonl")).contains("\"task\":\"Side\""));

    // and a commit there is the stamped repo's to judge
    write(&tree, "lib/z.js", "z\n");
    git(&tree, &["add", "-A"]);
    let asked = decision(&side.hook(
        "PreToolUse",
        json!({ "tool_name": "Bash", "tool_input": { "command": "git commit -m z" } }),
    ));
    assert_eq!(asked.0.as_deref(), Some("ask"));
}

#[test]
fn private_notes_keep_every_worktrees_handoff_and_a_fresh_clone_has_none() {
    let lab = Lab::new("private-stream");
    let repo = lab.repo(false);
    let args = [
        "init",
        "--tracked",
        "--notes",
        "docs",
        "--private",
        ".private",
    ];
    assert_eq!(lab.bin(&repo, &args).status, 0);
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "Stamp"]);
    let side = lab.stream(&repo, "side", "side");
    let handoff = std::path::PathBuf::from(native(&repo, ".private/streams/side/handoff.md"));

    // the marker and the notes came with the branch; the private folder
    // exists only in the main checkout
    assert!(exists(&side.tree.join(MARKER)));
    assert!(!exists(&side.tree.join(".private")));
    let told = side.start().stdout;
    assert!(told.contains(&format!(
        "{} is a blank heeded just wrote",
        handoff.display()
    )));
    assert!(told.contains(&format!("plan.md in {}", side.tree.join("docs").display())));
    side.edit("lib/x.js", "x\n");
    let refused = side.stop();
    assert_eq!(refused.status, 2);
    assert!(refused.stderr.contains(&handoff.display().to_string()));
    assert!(!git_out(&repo, &["status", "--porcelain", "-uall"]).contains(".private"));

    // a clone has no private notes, so a session in it is one task with
    // no handoff: nothing is said, and nothing is owed
    let clone = lab.dir("clone");
    let from = repo.display().to_string();
    git(
        &lab.tmp,
        &["clone", "-q", &from, &clone.display().to_string()],
    );
    let cloud = lab.session(&clone, "cloud");
    assert_eq!(cloud.start().stdout, "");
    cloud.edit("lib/c.js", "c\n");
    assert_eq!(cloud.stop().status, 0);
}

/// Runs `heeded handoff` as a session's shell does, bracketed by its hooks.
fn hands_off(lab: &Lab, side: &Stream, call: &str, did: &str) {
    let event = json!({
        "tool_name": "Bash",
        "tool_use_id": call,
        "tool_input": { "command": "heeded handoff", "description": "Hand off" }
    });

    side.hook("PreToolUse", event.clone());
    let ran = lab.bin_at(&lab.home, &side.tree, &["handoff"], Some(&handed(did)));
    assert_eq!(ran.status, 0, "{}", ran.stderr);
    side.hook("PostToolUse", event);
}

#[test]
fn a_stream_session_settles_up_through_the_handoff_command() {
    let private = [
        "init",
        "--tracked",
        "--notes",
        "docs",
        "--private",
        ".private",
    ];
    let cases: [(&str, &[&str], &str); 3] = [
        ("hidden", &["init"], ".heeded"),
        ("private", &private, ".private"),
        ("tracked", &["init", "--tracked"], ".heeded"),
    ];

    for (name, args, notes) in cases {
        let lab = Lab::new(&format!("hands-off-{name}"));
        let repo = lab.repo(false);
        assert_eq!(lab.bin(&repo, args).status, 0);
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-q", "--allow-empty", "-m", "Stamp"]);
        let side = lab.stream(&repo, "side", "side");
        let holds = if name == "tracked" { &side.tree } else { &repo };
        let handoff = native(holds, &format!("{notes}/streams/side/handoff.md"));
        let project = repo.join(notes).join("handoff.md");
        let before = read(&project);

        side.start();
        side.edit("lib/x.js", "x\n");
        let refused = side.stop();
        assert_eq!(refused.status, 2, "{name}");
        assert!(refused.stderr.contains(&handoff), "{name}");
        assert!(refused.stderr.contains("`heeded handoff`"), "{name}");

        hands_off(&lab, &side, "c1", "Added x");
        assert_eq!(read(std::path::Path::new(&handoff)), handed("Added x"));
        assert_eq!(side.stop().status, 0, "{name}");
        assert_eq!(read(&project), before, "{name}");

        // with another session mid-turn in the worktree it settles this
        // session's work, and only this session's
        let other = Stream {
            session: lab.session(&repo, "other"),
            tree: side.tree.clone(),
        };
        other.start();
        other.hook("UserPromptSubmit", json!({}));
        side.hook("UserPromptSubmit", json!({}));
        let writes = |by: &Stream, call: &str, file: &str| {
            let path = by.tree.join(file).display().to_string();
            let event = json!({
                "tool_name": "Write",
                "tool_use_id": call,
                "tool_input": { "file_path": path }
            });
            by.hook("PreToolUse", event.clone());
            write(&by.tree, file, "y\n");
            by.hook("PostToolUse", event);
        };
        writes(&other, "o1", "lib/o.js");
        writes(&side, "c2", "lib/y.js");
        assert_eq!(side.stop().status, 2, "{name}");
        hands_off(&lab, &side, "c3", "Added x and y");
        assert_eq!(side.stop().status, 0, "{name}");
        assert_eq!(other.stop().status, 2, "{name}");
    }
}

#[test]
fn a_repeated_refusal_says_what_to_do_when_the_handoff_cannot_be_written() {
    let lab = Lab::new("repeated");
    let session = lab.started(true);
    session.edit("work.txt", "work\n");

    let said: Vec<String> = (0..MAX_BLOCKS).map(|_| session.stop().stderr).collect();
    assert!(!said[0].contains("Refused again"));
    assert!(said[1].contains("Refused again") && said[1].contains("tell the user"));
    assert!(said[1].contains("after 1 more refusal"));
    assert!(said[2].contains("the last refusal"));
}

#[test]
fn a_session_is_told_of_the_other_streams_and_the_files_they_share() {
    let lab = Lab::new("brief");
    let main = lab.started(true);
    let repo = &main.repo;
    let commit = |at: &std::path::Path, message: &str| {
        git(at, &["add", "-A"]);
        git(at, &["commit", "-q", "-m", message]);
    };

    // with no other line of work there is nothing to say
    assert!(!lab.session(repo, "alone").start().stdout.contains("stream"));

    let side = lab.stream(repo, "side", "side");
    side.start();
    side.edit("README.md", "side\n");
    side.edit("lib/side.js", "side\n");
    commit(&side.tree, "Side work");
    write(repo, "README.md", "main\n");
    write(repo, "lib/main.js", "main\n");
    commit(repo, "Main work");

    let told = lab.session(repo, "main-again").start().stdout;
    assert!(told.contains(&format!(
        "- stream `side`: branch side, in {}, ",
        side.tree.display()
    )));
    assert!(told.contains("files changed both here and there"));
    assert!(told.contains("- stream `side`: README.md\n") || told.ends_with("`side`: README.md"));

    let again = lab.session(repo, "side-again");
    let told = again
        .hook(
            "SessionStart",
            json!({ "cwd": side.tree.display().to_string() }),
        )
        .stdout;
    assert!(told.contains("- the main checkout: README.md"));
    assert!(!told.contains("lib/main.js"));
}

#[test]
fn a_session_moves_into_a_stream_it_started_and_back_when_it_lands() {
    let lab = Lab::new("pass");
    let repo = lab.repo(false);
    assert_eq!(lab.bin(&repo, &["init"]).status, 0);
    let session = lab.session(&repo, "mover");
    session.start();
    let tree = repo.join(".worktrees").join("search");
    let handoff = std::path::PathBuf::from(native(&repo, ".heeded/streams/search/handoff.md"));
    let at = |cwd: &std::path::Path, event: &str, extra: serde_json::Value| {
        let mut input = json!({ "cwd": cwd.display().to_string() });
        input
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        session.hook(event, input)
    };
    let wrote = |cwd: &std::path::Path, file: &std::path::Path, text: &str| {
        std::fs::write(file, text).unwrap();
        at(
            cwd,
            "PostToolUse",
            json!({ "tool_name": "Write", "tool_input": { "file_path": file.display().to_string() } }),
        )
    };
    let ran = |cwd: &std::path::Path, said: &str| {
        at(
            cwd,
            "PostToolUse",
            json!({ "tool_name": "Bash", "tool_input": { "description": said } }),
        )
    };

    // without a pass, a session that wanders into a worktree is still the
    // main checkout's, as a subagent's work there would be
    git(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "other",
            ".claude/worktrees/other",
        ],
    );
    let other = repo.join(".claude").join("worktrees").join("other");
    wrote(&other, &other.join("o.txt"), "o\n");
    let refused = session.stop();
    assert_eq!(refused.status, 2);
    assert!(refused.stderr.contains(&native(&repo, HANDOFF)));
    session.edit(HANDOFF, "# Handoff\n\nLooked at other.\n");
    assert_eq!(session.stop().status, 0);

    // `heeded stream start` leaves the pass; the next move there takes it
    session.bash("Start the stream", || {
        assert_eq!(lab.bin(&repo, &["stream", "start", "search"]).status, 0);
    });
    wrote(&tree, &tree.join("search.txt"), "search\n");
    let refused = at(&tree, "Stop", json!({}));
    assert_eq!(refused.status, 2);
    assert!(refused.stderr.contains(&handoff.display().to_string()));
    assert!(refused.stderr.contains("- Write search.txt"));
    assert!(!refused.stderr.contains("worktrees"));

    // a pass is used once: another session there is not carried along,
    // and starts as that stream's by being first seen in it
    wrote(&tree, &handoff, "# Handoff\n\nLast session: now (test)\n");
    assert_eq!(at(&tree, "Stop", json!({})).status, 0);
    assert_eq!(
        moves(&journal(&repo.join(".heeded/streams/search/journal.jsonl"))),
        vec![
            pair("Write", "search.txt"),
            pair("Write", "../../.heeded/streams/search/handoff.md")
        ]
    );

    // land, go back, and the project's handoff is owed for the landing
    git(&tree, &["add", "-A"]);
    git(&tree, &["commit", "-q", "-m", "Add search"]);
    ran(&tree, "Commit it");
    wrote(&tree, &handoff, "# Handoff\n\nLast session: later (test)\n");
    let landed = lab.bin(&tree, &["stream", "land"]);
    assert_eq!(landed.status, 0, "{}", landed.stderr);
    ran(&tree, "Land it");
    assert_eq!(at(&tree, "Stop", json!({})).status, 0);

    ran(&repo, "Back in the main checkout");
    let refused = session.stop();
    assert_eq!(refused.status, 2);
    assert!(refused.stderr.contains(&native(&repo, HANDOFF)));
    assert!(refused.stderr.contains("- Bash Land stream search"));
    let told = lab.bin(&repo, &["moves"]).stdout;
    assert!(told.contains("- Bash Land stream search"));
    assert!(told.contains("Streams done with, to fold into this handoff:\n- `search`"));
    session.edit(HANDOFF, "# Handoff\n\nLanded search.\n");
    assert_eq!(session.stop().status, 0);

    // a session started in the worktree itself is not moved by the pass
    let stay = lab.session(&other, "stays");
    stay.start();
    assert_eq!(lab.bin(&other, &["stream", "land"]).status, 1);
    stay.edit("stay.txt", "stay\n");
    let refused = stay.stop();
    assert_eq!(refused.status, 2);
    assert!(refused.stderr.contains("streams"));
}

/// A session that `heeded stream start` moved from the main checkout into
/// a stream, where it has committed its work.
struct Mover<'a> {
    lab: &'a Lab,
    session: Session<'a>,
    repo: std::path::PathBuf,
    tree: std::path::PathBuf,
}

impl Mover<'_> {
    fn new(lab: &Lab) -> Mover<'_> {
        let repo = lab.repo(false);
        assert_eq!(lab.bin(&repo, &["init"]).status, 0);
        let session = lab.session(&repo, "mover");
        session.start();
        session.bash("Start the stream", || {
            assert_eq!(lab.bin(&repo, &["stream", "start", "search"]).status, 0);
        });
        let mover = Mover {
            tree: repo.join(".worktrees").join("search"),
            lab,
            session,
            repo,
        };
        write(&mover.tree, "search.txt", "search\n");
        mover.ran(&mover.tree, "Write search");
        git(&mover.tree, &["add", "-A"]);
        git(&mover.tree, &["commit", "-q", "-m", "Add search"]);
        mover.ran(&mover.tree, "Commit search");

        mover
    }

    fn at(&self, cwd: &std::path::Path, event: &str, extra: serde_json::Value) -> Ran {
        let mut input = json!({ "cwd": cwd.display().to_string() });
        input
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());

        self.session.hook(event, input)
    }

    fn ran(&self, cwd: &std::path::Path, said: &str) -> Ran {
        let input = json!({ "tool_name": "Bash", "tool_input": { "description": said } });

        self.at(cwd, "PostToolUse", input)
    }

    fn hands_off(&self, cwd: &std::path::Path, did: &str) {
        let ran = self
            .lab
            .bin_at(&self.lab.home, cwd, &["handoff"], Some(&handed(did)));
        assert_eq!(ran.status, 0, "{}", ran.stderr);
        self.ran(cwd, "Hand off");
    }

    fn merge(&self) {
        git(&self.repo, &["merge", "-q", "--ff-only", "search"]);
    }

    fn drop_stream(&self) {
        let ran = self.lab.bin(&self.repo, &["streams", "--drop", "search"]);
        assert_eq!(ran.status, 0, "{}", ran.stderr);
    }

    /// The gate works in the main checkout as if the session never left.
    fn is_gated_in_main(&self) {
        self.hands_off(&self.repo, "Folded search in");
        assert_eq!(self.session.stop().status, 0);
        self.session.edit("later.txt", "later\n");
        assert!(moves(&self.session.journal()).contains(&pair("Edit", "later.txt")));
        let refused = self.session.stop();
        assert_eq!(refused.status, 2);
        assert!(refused.stderr.contains(&native(&self.repo, HANDOFF)));
        assert!(refused.stderr.contains("- Edit later.txt"));
        assert!(!refused.stderr.contains("Refused again"));
    }
}

#[test]
fn a_session_whose_stream_is_merged_by_hand_and_dropped_is_the_main_checkouts_again() {
    let lab = Lab::new("dropped");
    let mover = Mover::new(&lab);
    mover.hands_off(&mover.tree, "Added search");
    assert_eq!(mover.at(&mover.tree, "Stop", json!({})).status, 0);

    mover.merge();
    mover.ran(&mover.repo, "Merge it");
    mover.drop_stream();
    mover.ran(&mover.repo, "Drop the stream");
    assert!(!exists(&mover.tree));

    // it owes the project's handoff for the landing, not a marker
    let refused = mover.session.stop();
    assert_eq!(refused.status, 2);
    assert!(!refused.stderr.contains(MARKER), "{}", refused.stderr);
    assert!(refused.stderr.contains(&native(&mover.repo, HANDOFF)));
    assert!(
        refused
            .stderr
            .contains("- Bash Leave stream search, its worktree was removed")
    );
    let told = lab.bin(&mover.repo, &["moves"]).stdout;
    assert!(
        told.contains("- Bash Merge it\n- Bash Leave stream search"),
        "{told}"
    );
    mover.is_gated_in_main();
}

#[test]
fn dropping_a_stream_is_not_a_way_past_what_is_owed_in_it() {
    let lab = Lab::new("dropped-owing");
    let mover = Mover::new(&lab);
    mover.merge();
    mover.drop_stream();
    mover.ran(&mover.repo, "Drop the stream");

    let refused = mover.session.stop();
    assert_eq!(refused.status, 2);
    for owed in ["- Bash Write search", "- Bash Commit search"] {
        assert!(refused.stderr.contains(owed), "{}", refused.stderr);
        assert!(lab.bin(&mover.repo, &["moves"]).stdout.contains(owed));
    }
    mover.is_gated_in_main();
}

#[test]
fn a_worktree_removed_without_heeded_gives_its_session_back_too() {
    let lab = Lab::new("removed");
    let mover = Mover::new(&lab);
    mover.hands_off(&mover.tree, "Added search");
    let tree = mover.tree.display().to_string();
    git(&mover.repo, &["worktree", "remove", &tree]);

    // the first heard from it is work in the main checkout, which counts
    mover.session.edit("first.txt", "first\n");
    let refused = mover.session.stop();
    assert_eq!(refused.status, 2);
    assert!(
        refused.stderr.contains("- Edit first.txt"),
        "{}",
        refused.stderr
    );
    assert!(refused.stderr.contains("Leave stream search"));
    mover.is_gated_in_main();
}

#[test]
fn a_session_back_from_a_removed_worktree_owes_nothing_for_anothers_work() {
    let lab = Lab::new("removed-shared");
    let mover = Mover::new(&lab);
    mover.hands_off(&mover.tree, "Added search");
    let tree = mover.tree.display().to_string();
    git(&mover.repo, &["worktree", "remove", &tree]);
    let other = lab.session(&mover.repo, "other");
    other.start();
    other.prompt();
    other.writes("o1", "other.txt", "other\n");

    mover
        .session
        .call("m1", "Bash", json!({ "description": "Look" }), || {});
    let refused = mover.session.stop();
    assert!(refused.stderr.contains("Leave stream search"));
    assert!(!refused.stderr.contains("Bash Look"), "{}", refused.stderr);

    mover.session.writes("m2", "mine.txt", "mine\n");
    assert!(mover.session.stop().stderr.contains("- Edit mine.txt"));
}

#[test]
fn a_blank_stream_that_is_removed_leaves_its_session_owing_nothing() {
    let lab = Lab::new("removed-blank");
    let repo = lab.repo(false);
    assert_eq!(lab.bin(&repo, &["init"]).status, 0);
    let side = lab.stream(&repo, "side", "side");
    side.start();
    side.bash("Look around", || {});
    let closed = lab.bin(&repo, &["stream", "close", "side"]);
    assert_eq!(closed.status, 0, "{}", closed.stderr);
    assert!(!exists(&side.tree));

    side.session.bash("Back", || {});
    assert_eq!(side.session.stop().status, 0);
    side.session.edit("later.txt", "later\n");
    assert_eq!(side.session.stop().status, 2);
}

#[test]
fn a_session_started_in_a_worktree_that_is_removed_is_let_go_and_told() {
    let lab = Lab::new("removed-home");
    let repo = lab.repo(false);
    assert_eq!(lab.bin(&repo, &["init"]).status, 0);
    let tree = repo.join(".worktrees").join("stay");
    let at = tree.display().to_string();
    git(&repo, &["worktree", "add", "-q", "-b", "stay", &at]);
    let stay = lab.session(&tree, "stay");
    stay.start();
    stay.edit("stay.txt", "stay\n");
    assert_eq!(stay.stop().status, 2);
    git(&repo, &["worktree", "remove", "--force", &at]);

    stay.bash("Anything", || {});
    for _ in 0..2 {
        let gone = stay.stop();
        assert_eq!(gone.status, 0, "{}", gone.stderr);
        let said = gone.json()["systemMessage"]
            .as_str()
            .unwrap_or("")
            .to_string();
        assert!(said.contains(&format!("{at}, was removed")), "{said}");
        assert!(said.contains("1 move"), "{said}");
    }
    // nothing of it lands on the main checkout, which is not its own
    assert!(journal(&repo.join(JOURNAL)).is_empty());
}

#[test]
fn closing_a_stream_owes_the_project_only_what_was_handed_off() {
    let lab = Lab::new("close-pass");
    let repo = lab.repo(false);
    assert_eq!(lab.bin(&repo, &["init"]).status, 0);
    let session = lab.session(&repo, "reviewer");
    session.start();
    let at = |cwd: &std::path::Path, event: &str, extra: serde_json::Value| {
        let mut input = json!({ "cwd": cwd.display().to_string() });
        input
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        session.hook(event, input)
    };
    let ran = |cwd: &std::path::Path, said: &str| {
        at(
            cwd,
            "PostToolUse",
            json!({ "tool_name": "Bash", "tool_input": { "description": said } }),
        )
    };
    let enter = |name: &str| {
        assert_eq!(lab.bin(&repo, &["stream", "start", name]).status, 0);
        let tree = repo.join(".worktrees").join(name);
        ran(&tree, "Look around");
        tree
    };

    // looked and left: back in the main checkout nothing is owed
    let tree = enter("looked");
    assert_eq!(lab.bin(&tree, &["stream", "close"]).status, 0);
    ran(&repo, "Back");
    assert_eq!(session.stop().status, 0);
    assert!(session.journal().is_empty());
    assert_eq!(lab.bin(&repo, &["streams", "--drop", "looked"]).status, 0);

    // found something and handed it off: the project's handoff is owed it
    let tree = enter("found");
    let handoff = std::path::PathBuf::from(native(&repo, ".heeded/streams/found/handoff.md"));
    std::fs::write(&handoff, "# Handoff\n\nLast session: now (test)\n").unwrap();
    at(
        &tree,
        "PostToolUse",
        json!({ "tool_name": "Write", "tool_input": { "file_path": handoff.display().to_string() } }),
    );
    assert_eq!(lab.bin(&tree, &["stream", "close"]).status, 0);
    ran(&repo, "Back");
    let refused = session.stop();
    assert_eq!(refused.status, 2);
    assert!(refused.stderr.contains("- Bash Close stream found"));
    assert!(refused.stderr.contains(&native(&repo, HANDOFF)));
}

// shared checkouts

#[test]
fn a_session_owes_nothing_for_another_sessions_work_in_its_checkout() {
    let lab = Lab::new("shared");
    let a = lab.started(true);
    let b = lab.session(&a.repo, "reader");
    b.start();

    // told once, when the other is first found mid-turn
    assert_eq!(a.prompt().stdout, "");
    let told = b.prompt().stdout;
    assert!(told.contains("another session (session_") && told.contains("worktree of your own"));
    assert_eq!(b.prompt().stdout, "");

    a.writes("a1", "a.txt", "a\n");
    b.call("b1", "Bash", json!({ "description": "List files" }), || {});
    assert_eq!(b.stop().status, 0);

    // b's own work is still b's, and a's handoff does not settle it
    b.prompt();
    b.writes("b2", "b.txt", "b\n");
    a.writes("a2", HANDOFF, "# Handoff\n\nAdded a.\n");
    assert_eq!(a.stop().status, 0);
    let refused = b.stop();
    assert_eq!(refused.status, 2);
    assert!(refused.stderr.contains("- Edit b.txt"));
    assert!(!refused.stderr.contains("a.txt"));

    b.writes("b3", HANDOFF, "# Handoff\n\nAdded a and b.\n");
    assert_eq!(b.stop().status, 0);
    assert_eq!(
        moves(&a.journal()),
        vec![
            pair("Edit", "a.txt"),
            pair("Edit", "b.txt"),
            pair("Edit", HANDOFF),
            pair("Edit", HANDOFF)
        ]
    );

    // a command of b's that never came back may have changed things
    a.prompt();
    b.prompt();
    b.hook(
        "PreToolUse",
        json!({ "tool_name": "Bash", "tool_use_id": "b4", "tool_input": { "command": "false" } }),
    );
    write(&a.repo, "c.txt", "c\n");
    assert_eq!(b.stop().status, 2);
}

#[test]
fn a_session_alone_in_its_checkout_is_judged_as_before_with_calls_marked() {
    let lab = Lab::new("alone");
    let session = lab.started(true);
    session.prompt();

    session.writes("c1", "one.txt", "one\n");
    // between calls, in the middle of a turn, a change is still its own
    write(&session.repo, "two.txt", "two\n");
    session.call("c2", "Bash", json!({ "description": "Look" }), || {});
    let refused = session.stop();
    assert_eq!(refused.status, 2);
    assert!(refused.stderr.contains("- Edit one.txt\n- Bash Look"));

    session.writes("c3", HANDOFF, "# Handoff\n\nDid.\n");
    assert_eq!(session.stop().status, 0);
}

#[test]
fn the_changelog_reminder_believes_a_command_that_writes_and_stages_it() {
    let lab = Lab::new("changelog-same");
    let session = lab.started(true);
    let repo = &session.repo;
    write(
        repo,
        MARKER,
        &json!({ "notes": NOTES, "checks": { "changelog": true } }).to_string(),
    );
    write(repo, "lib/a.js", "export const a = 1\n");
    let bash = |command: &str| {
        decision(&session.hook(
            "PreToolUse",
            json!({ "tool_name": "Bash", "tool_input": { "command": command } }),
        ))
    };

    let (verdict, _) = bash("echo '- a' >> CHANGELOG.md && git add -A && git commit -m a");
    assert_eq!(verdict.as_deref(), Some("ask"));

    let (verdict, why) = bash("git add -A && git commit -m a");
    assert_eq!(verdict.as_deref(), Some("deny"));
    assert!(why.contains("before the command runs"));
}

// a shell command of the session's, as the hook after it sees it
fn shell(session: &Session, command: &str, said: &str) -> Ran {
    let input = json!({ "command": command, "description": said });

    session.hook(
        "PostToolUse",
        json!({ "tool_name": "Bash", "tool_input": input }),
    )
}

// the session runs `heeded stream read`; its scratch
fn reads(lab: &Lab, session: &Session, name: &str) -> std::path::PathBuf {
    let ran = lab.bin(&session.repo, &["stream", "read", name]);
    assert_eq!(ran.status, 0, "{}", ran.stderr);
    shell(
        session,
        &format!("heeded stream read {name}"),
        "Go read only",
    );

    session.repo.join(".scratch").join(name)
}

fn pre(session: &Session, tool: &str, input: serde_json::Value) -> (Option<String>, String) {
    let ran = session.hook(
        "PreToolUse",
        json!({ "tool_name": tool, "tool_input": input }),
    );
    assert_eq!(ran.status, 0);

    decision(&ran)
}

fn pre_edit(session: &Session, file: &std::path::Path) -> (Option<String>, String) {
    pre(
        session,
        "Edit",
        json!({ "file_path": file.display().to_string() }),
    )
}

#[test]
fn a_read_only_session_owes_nothing_and_writes_only_its_scratch() {
    let lab = Lab::new("reads");
    let session = lab.started(true);
    let repo = &session.repo;
    let deny = Some("deny".to_string());
    let scratch = reads(&lab, &session, "looking");

    // scratch is not work: git does not see it, and nothing is logged
    session.edit(".scratch/looking/notes.md", "found it\n");
    session.bash("Dump a table", || {
        write(repo, ".scratch/looking/table.txt", "1\n")
    });
    assert_eq!(session.stop().status, 0);
    assert!(session.journal().is_empty());
    assert!(git_out(repo, &["status", "--porcelain"]).is_empty());

    // an edit anywhere else in the repo is refused before it is made, a
    // notebook's and a commit too; outside the repo is not heeded's say
    let (said, why) = pre_edit(&session, &repo.join("lib").join("a.js"));
    assert_eq!(said, deny);
    assert!(why.contains("read only") && why.contains(&scratch.display().to_string()));
    assert!(why.contains("heeded stream write") && why.contains("heeded stream start <branch>"));
    assert_eq!(pre_edit(&session, &repo.join(HANDOFF)).0, deny);
    assert_eq!(pre_edit(&session, &scratch.join("more.md")).0, None);
    assert_eq!(pre_edit(&session, &lab.tmp.join("elsewhere.md")).0, None);
    let book = json!({ "notebook_path": repo.join("a.ipynb").display().to_string() });
    assert_eq!(pre(&session, "NotebookEdit", book).0, deny);
    let commit = pre(&session, "Bash", json!({ "command": "git commit -m x" }));
    assert_eq!(commit.0, deny);
    assert!(commit.1.contains("rules out a commit"));
    assert_eq!(
        pre(&session, "Bash", json!({ "command": "npm run check" })).0,
        None
    );

    // a change made some other way is asked for at stop, and is no move
    // in the journal: put back, it was never made
    session.bash("Dump it", || write(repo, "out.txt", "1\n"));
    let refused = session.stop();
    assert_eq!(refused.status, 2);
    assert!(
        refused
            .stderr
            .contains("read only here, and it changed the repo")
    );
    assert!(refused.stderr.contains("- Bash Dump it"));
    assert!(refused.stderr.contains(&scratch.display().to_string()));
    assert!(session.journal().is_empty());
    session.bash("Move it to scratch", || {
        std::fs::rename(repo.join("out.txt"), scratch.join("out.txt")).unwrap()
    });
    assert_eq!(session.stop().status, 0);

    // it is held to what changes while a command of its own runs, and
    // to nothing else: someone editing by hand beside it is not its doing
    session.prompt();
    write(repo, "by-hand.txt", "1\n");
    session.call("c1", "Bash", json!({ "description": "Search" }), || {});
    write(repo, "by-hand.txt", "2\n");
    session.edit(".scratch/looking/notes.md", "found more\n");
    write(repo, "by-hand.txt", "3\n");
    assert_eq!(session.stop().status, 0);
    session.prompt();
    session.call("c2", "Bash", json!({ "description": "Build" }), || {
        write(repo, "built.txt", "1\n")
    });
    let refused = session.stop();
    assert_eq!(refused.status, 2);
    assert!(refused.stderr.ends_with("Changed:\n- Bash Build\n"));
    session.call("c3", "Bash", json!({ "description": "Clean" }), || {
        std::fs::remove_file(repo.join("built.txt")).unwrap()
    });
    assert_eq!(session.stop().status, 0);
    std::fs::remove_file(repo.join("by-hand.txt")).unwrap();

    // it is told again at a start, as after its context is compacted
    let told = session.start().stdout;
    assert!(told.contains("this session is read only in this checkout"));
    assert!(told.contains(&scratch.display().to_string()));

    // switched to write, it owes the handoff for what it changed while
    // read only and had not put back, and may edit again
    session.bash("Dump it again", || write(repo, "out.txt", "2\n"));
    assert_eq!(lab.bin(repo, &["stream", "write"]).status, 0);
    shell(&session, "heeded stream write", "Switch to write");
    assert_eq!(pre_edit(&session, &repo.join("lib").join("a.js")).0, None);
    let refused = session.stop();
    assert_eq!(refused.status, 2);
    assert!(refused.stderr.contains(&native(repo, HANDOFF)));
    assert!(refused.stderr.contains("- Bash Dump it again"));
    // (the first line is the file changed by hand, found between turns)
    assert_eq!(
        moves(&session.journal()),
        vec![pair("outside", ""), pair("Bash", "Dump it again")]
    );
    session.edit(HANDOFF, "# Handoff\n\nDumped it.\n");
    assert_eq!(session.stop().status, 0);
    assert!(!session.start().stdout.contains("read only"));
}

#[test]
fn a_pass_to_read_is_taken_only_by_the_session_that_asked() {
    let lab = Lab::new("asked");
    let session = lab.started(true);
    let repo = &session.repo;

    // someone runs the command in a terminal: no session's command was it
    assert_eq!(lab.bin(repo, &["stream", "read"]).status, 0);
    shell(&session, "cargo test", "Run the tests");
    assert_eq!(pre_edit(&session, &repo.join("a.js")).0, None);
    // nor is a subagent's the session's to be bound by
    session.hook(
        "PostToolUse",
        json!({
            "tool_name": "Bash",
            "agent_id": "a1",
            "tool_input": { "command": "heeded stream read" }
        }),
    );
    assert_eq!(pre_edit(&session, &repo.join("a.js")).0, None);

    // a command that failed left no pass, whatever the session ran
    write(
        repo,
        MARKER,
        "{ \"notes\": \".heeded\", \"streams\": { \"scratch\": \"../out\" } }\n",
    );
    let other = lab.session(repo, "other");
    other.start();
    shell(&session, "heeded stream read", "Take it");
    assert_ne!(lab.bin(repo, &["stream", "read"]).status, 0);
    shell(&other, "heeded stream read", "Go read only");
    assert_eq!(pre_edit(&other, &repo.join("a.js")).0, None);
    assert_eq!(
        pre_edit(&session, &repo.join("a.js")).0,
        Some("deny".to_string())
    );
}

#[test]
fn a_read_only_session_and_one_that_writes_share_a_checkout_untroubled() {
    let lab = Lab::new("beside");
    let writer = lab.started(true);
    let reader = lab.session(&writer.repo, "reader");
    reader.start();
    reads(&lab, &reader, "beside");

    // neither is told to take a worktree, whichever is mid-turn
    writer.prompt();
    assert_eq!(reader.prompt().stdout, "");
    assert_eq!(writer.prompt().stdout, "");

    // what changes while the reader runs something is not held against
    // it: there is no telling whose it is, and the writer owes it
    writer.writes("w1", "a.txt", "a\n");
    reader.call(
        "r1",
        "Bash",
        json!({ "description": "Run the tests" }),
        || write(&writer.repo, "b.txt", "b\n"),
    );
    assert_eq!(reader.stop().status, 0);
    let refused = writer.stop();
    assert_eq!(refused.status, 2);
    assert!(refused.stderr.contains("- Edit a.txt"));
    writer.writes("w2", HANDOFF, "# Handoff\n\nAdded a and b.\n");
    assert_eq!(writer.stop().status, 0);
    assert_eq!(reader.stop().status, 0);

    // each is judged as if alone: no call is marked with how the repo
    // looked, which costs a git status, though the other is mid-turn
    writer.prompt();
    reader.prompt();
    for (session, call) in [(&writer, "w3"), (&reader, "r2")] {
        let begun = json!({ "tool_name": "Bash", "tool_use_id": call, "tool_input": {} });
        session.hook("PreToolUse", begun.clone());
        let mark = lab
            .state
            .join(format!("calls-{}", session.id.replace('-', "_")))
            .join(format!("{call}.json"));
        assert_eq!(read(&mark), "null", "{call}");
        session.hook("PostToolUse", begun);
    }
    assert_eq!(writer.stop().status, 0);
    assert_eq!(reader.stop().status, 0);

    // with the writer gone quiet the reader is alone, and held to its own
    reader.prompt();
    reader.bash("Dump it", || write(&writer.repo, "out.txt", "1\n"));
    assert_eq!(reader.stop().status, 2);
    // and, having changed the checkout, is someone the writer must know of
    let told = writer.prompt().stdout;
    assert!(told.contains("another session (reader)"), "{told}");
}

#[test]
fn a_read_only_session_that_takes_a_worktree_writes_there() {
    let lab = Lab::new("promoted");
    let repo = lab.repo(false);
    assert_eq!(lab.bin(&repo, &["init"]).status, 0);
    let session = lab.session(&repo, "asker");
    session.start();
    reads(&lab, &session, "asking");
    let tree = repo.join(".worktrees").join("fix");
    let at = |event: &str, extra: serde_json::Value| {
        let mut input = json!({ "cwd": tree.display().to_string() });
        input
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        session.hook(event, input)
    };

    // its first act in the worktree may be an edit, which the guard sees
    // before any hook has moved the session there
    assert_eq!(lab.bin(&repo, &["stream", "start", "fix"]).status, 0);
    shell(&session, "heeded stream start fix", "Start the stream");
    let file = tree.join("fix.txt").display().to_string();
    let edit = json!({ "tool_name": "Write", "tool_input": { "file_path": file } });
    assert_eq!(decision(&at("PreToolUse", edit.clone())).0, None);
    write(&tree, "fix.txt", "fixed\n");
    at("PostToolUse", edit);

    let refused = at("Stop", json!({}));
    assert_eq!(refused.status, 2);
    assert!(
        refused
            .stderr
            .contains(&native(&repo, ".heeded/streams/fix/handoff.md"))
    );
    assert!(refused.stderr.contains("- Write fix.txt"));
    assert!(!at("SessionStart", json!({})).stdout.contains("read only"));
}
