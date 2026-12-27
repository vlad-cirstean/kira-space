//! The icons of an exec card. The backend owns the structure; an id it adds falls back by shape.

fn field(id: &str) -> Option<&'static str> {
    Some(match id {
        "namespace" | "allNamespaces" => "symbol-namespace",
        "selector" | "filter" => "filter",
        "pod" | "container" | "containers" => "vm",
        "replicas" => "layers",
        "toRevision" | "since" => "history",
        "file" | "dockerfile" => "file-code",
        "kustomization" | "buildContext" | "directory" => "folder",
        "kind" | "resource" => "symbol-class",
        "image" => "package",
        "newTag" | "tags" | "tag" | "labels" | "addLabel" | "removeLabel" => "tag",
        "ports" => "plug",
        "env" | "buildArg" => "symbol-variable",
        "mounts" => "file-symlink-directory",
        "network" => "broadcast",
        "workdir" => "folder-opened",
        "user" | "author" | "assignee" => "person",
        "platform" => "device-desktop",
        "buildTarget" => "symbol-constant",
        "pullRequest" => "git-pull-request",
        "issue" => "issues",
        "run" | "job" => "play-circle",
        "workflow" => "github-action",
        "endpoint" | "host" => "globe",
        "method" => "arrow-swap",
        "base" | "head" | "ref" | "branch" | "newBranch" | "refspec" => "git-branch",
        "reviewers" | "addReviewer" => "person-add",
        "review" | "comments" => "comment-discussion",
        "mergeMethod" | "autoMerge" => "git-merge",
        "title" => "note",
        "body" | "message" => "comment",
        "fields" => "symbol-key",
        "json" => "json",
        "state" | "status" => "pulse",
        "revision" | "startPoint" => "git-commit",
        "remote" => "cloud",
        "stash" => "git-stash",
        "path" | "paths" | "source" | "destination" => "file",
        "pattern" | "grep" => "search",
        "output" | "format" => "output",
        "tail" | "last" | "limit" | "maxCount" | "contextLines" | "paginate" => "list-flat",
        "lines" | "maxFilesize" => "symbol-ruler",
        "maxTime" => "clock",
        "command" => "terminal",
        "writesTo" | "appendsTo" => "save",
        "force" | "forceDelete" => "zap",
        "delete" | "deleteBranch" | "removeVolumes" | "autoRemove" => "trash",
        "dryRun" => "shield",
        "detach" => "debug-disconnect",
        "skipPrompt" => "debug-step-over",
        "followRedirects" => "arrow-right",
        "noCache" => "refresh",
        "all" => "check-all",
        "draft" => "edit",
        _ => return None,
    })
}

fn action(id: &str) -> Option<&'static str> {
    Some(match id {
        "get" | "view" | "describe" | "inspect" | "ls" | "list" | "show" | "status" | "top"
        | "checks" | "history" => "eye",
        "logs" | "log" => "output",
        "diff" => "git-compare",
        "delete" | "rm" | "rmi" | "remove" | "prune" | "clean" => "trash",
        "scale" => "arrow-both",
        "apply" | "create" | "edit" | "add" => "edit",
        "run" | "exec" | "start" => "play",
        "stop" | "kill" | "cancel" => "debug-stop",
        "restart" | "rerun" => "debug-restart",
        "undo" | "revert" | "restore" => "discard",
        "pause" => "debug-pause",
        "resume" => "debug-continue",
        "merge" | "cherry-pick" => "git-merge",
        "pull" => "cloud-download",
        "push" => "cloud-upload",
        "fetch" => "sync",
        "build" => "tools",
        "tag" => "tag",
        "commit" => "git-commit",
        "switch" | "checkout" | "branch" => "git-branch",
        "comment" | "review" => "comment",
        "close" => "circle-slash",
        "reopen" => "issue-reopened",
        "ready" => "check",
        "api" => "globe",
        "stash" => "git-stash",
        "mv" => "arrow-right",
        "grep" | "blame" => "search",
        _ => return None,
    })
}

fn kind(id: &str) -> Option<&'static str> {
    Some(match id {
        "pod" | "po" => "vm",
        "deployment" | "deploy" | "replicaset" | "rs" => "layers",
        "statefulset" | "sts" => "database",
        "daemonset" | "ds" | "node" | "no" => "server",
        "service" | "svc" => "plug",
        "ingress" | "ing" => "globe",
        "namespace" | "ns" => "symbol-namespace",
        "configmap" | "cm" => "settings",
        "secret" => "key",
        "job" => "run-all",
        "cronjob" | "cj" => "clock",
        "persistentvolumeclaim" | "pvc" | "persistentvolume" | "pv" => "archive",
        "event" | "ev" => "bell",
        _ => return None,
    })
}

/// By id, then shape, then `check` for a flag that is on.
pub(super) fn field_icon(id: &str, shape: &str, verbs: &[String], is_bool: bool) -> &'static str {
    if id == "number" {
        return if verbs.first().is_some_and(|v| v == "pr") {
            "git-pull-request"
        } else {
            "issues"
        };
    }
    if let Some(found) = field(id) {
        return found;
    }
    match shape {
        "path" => "file",
        "kv" => "symbol-key",
        "mount" => "file-symlink-directory",
        "port" => "plug",
        "kind" => "symbol-class",
        "body" => "note",
        _ if is_bool => "check",
        _ => "symbol-field",
    }
}

/// The last verb word's icon, else the effect's.
pub(super) fn action_icon(verbs: &[String], effect: &str) -> &'static str {
    let found = verbs.last().and_then(|word| action(word));
    found.unwrap_or(match effect {
        "read" => "eye",
        "destructive" => "trash",
        _ => "edit",
    })
}

/// A kubectl kind word: any case, singular, plural or short, `kind.group` by its first part.
pub(super) fn kind_icon(word: &str) -> &'static str {
    let lower = word.to_lowercase();
    let first = lower.split('.').next().unwrap_or_default().trim();
    let singular = first.strip_suffix("ies").map_or_else(
        || first.strip_suffix('s').unwrap_or(first).to_owned(),
        |stem| format!("{stem}y"),
    );
    kind(first)
        .or_else(|| kind(&singular))
        .unwrap_or("symbol-class")
}
