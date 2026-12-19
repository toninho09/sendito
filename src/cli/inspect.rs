//! `sendito list`, `sendito show` and `sendito help`.

use serde_json::{Value, json};

use crate::*;
use sendito_store::Folder;

fn collection_root(path: Option<PathBuf>) -> Result<PathBuf, String> {
    let start = match path {
        Some(p) => p,
        None => std::env::current_dir().map_err(|e| e.to_string())?,
    };
    sendito_store::init::find_root(&start).ok_or_else(|| {
        format!(
            "no collection at {} (no .sendito directory found upwards)",
            start.display()
        )
    })
}

fn folder_json(coll: &sendito_store::Collection, rel: &str, name: &str) -> Value {
    let description = coll
        .load_folder(rel)
        .ok()
        .map(|f| f.description)
        .filter(|d| !d.trim().is_empty());
    json!({
        "path": rel,
        "name": name,
        "description": description,
    })
}

fn collect_folders(coll: &sendito_store::Collection, f: &Folder, out: &mut Vec<Value>) {
    for sub in &f.folders {
        out.push(folder_json(coll, &sub.rel, &sub.name));
        collect_folders(coll, sub, out);
    }
}

/// `sendito list`: list requests, or the whole collection as JSON.
pub(crate) fn list_cmd(path: Option<PathBuf>, json_out: bool) -> ExitCode {
    let root = match collection_root(path) {
        Ok(r) => r,
        Err(e) => {
            fail!("{e}");
            return ExitCode::from(3);
        }
    };
    let project = Project::open(&root, runner::default_keychain());
    for w in &project.warnings {
        warn!("{w}");
    }
    let tree = match project.coll.scan() {
        Ok(t) => t,
        Err(e) => {
            fail!("{e}");
            return ExitCode::from(3);
        }
    };
    let requests = tree.all_requests();
    if !json_out {
        for r in &requests {
            println!("{}\t{}\t{}", r.rel, r.badge, r.name);
        }
        return ExitCode::SUCCESS;
    }
    let req_json: Vec<Value> = requests
        .iter()
        .map(|r| {
            json!({
                "path": r.rel,
                "name": r.name,
                "badge": r.badge,
                "description": if r.description.is_empty() { None } else { Some(r.description.clone()) },
            })
        })
        .collect();
    let mut folders = vec![folder_json(&project.coll, "", &project.name)];
    collect_folders(&project.coll, &tree, &mut folders);
    let mut environments = Vec::new();
    for name in project.envs.list() {
        let file = match project.envs.load(&name) {
            Ok(f) => f,
            Err(e) => {
                warn!("{name}: {e}");
                continue;
            }
        };
        environments.push(json!({
            "name": name,
            "production": file.production,
            "variable_count": file.vars.len(),
        }));
    }
    let value = json!({
        "collection": project.name,
        "root": project.coll.root.display().to_string(),
        "requests": req_json,
        "folders": folders,
        "environments": environments,
    });
    println!(
        "{}",
        serde_json::to_string_pretty(&value).unwrap_or_else(|_| "{}".into())
    );
    ExitCode::SUCCESS
}

fn kind_name(req: &Request) -> &'static str {
    match req {
        Request::Http(_) => "http",
        Request::Grpc(_) => "grpc",
        Request::Ws(_) => "websocket",
        Request::Sse(_) => "sse",
        Request::Mqtt(_) => "mqtt",
        Request::Mcp(_) => "mcp",
    }
}

/// `sendito show`: the metadata and TOML of one request, without sending it.
pub(crate) fn show_cmd(request: &Path, env: Option<String>, json_out: bool) -> ExitCode {
    let (root, rel) = match locate(request) {
        Ok(v) => v,
        Err(e) => {
            fail!("{e}");
            return ExitCode::from(3);
        }
    };
    let project = Project::open(&root, runner::default_keychain());
    for w in &project.warnings {
        warn!("{w}");
    }
    if let Err((e, code)) = check_env(&project, &env) {
        fail!("{e}");
        return ExitCode::from(code);
    }
    let req = match project.coll.load(&rel) {
        Ok(r) => r,
        Err(e) => {
            fail!("{e}");
            return ExitCode::from(3);
        }
    };
    let folders: Vec<String> = match project.coll.chain(&rel) {
        Ok(chain) => chain.into_iter().map(|(rel, _)| rel).collect(),
        Err(e) => {
            fail!("{e}");
            return ExitCode::from(3);
        }
    };
    let toml = sendito_store::request_file::to_toml(&req);
    let name = sendito_store::collection::name_of(&rel).to_string();
    let desc = req.description();
    if !json_out {
        println!("path: {rel}");
        println!("kind: {}", kind_name(&req));
        println!("badge: {}", req.badge());
        println!("name: {name}");
        if !desc.is_empty() {
            println!("description: {desc}");
        }
        if !folders.is_empty() {
            println!("folders: {}", folders.join(", "));
        }
        println!();
        print!("{toml}");
        if !toml.ends_with('\n') {
            println!();
        }
        return ExitCode::SUCCESS;
    }
    let value = json!({
        "path": rel,
        "name": name,
        "kind": kind_name(&req),
        "badge": req.badge(),
        "description": if desc.is_empty() { None } else { Some(desc) },
        "folders": folders,
        "toml": toml,
    });
    println!(
        "{}",
        serde_json::to_string_pretty(&value).unwrap_or_else(|_| "{}".into())
    );
    ExitCode::SUCCESS
}

/// `sendito help [TOPIC]`.
pub(crate) fn help_cmd(topic: Option<&str>) -> ExitCode {
    match sendito_ui::app::cli_help(topic) {
        Ok(text) => {
            print!("{text}");
            if !text.ends_with('\n') {
                println!();
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            fail!("{e}");
            ExitCode::from(3)
        }
    }
}
