//! Dev servers running for a project: processes listening on a local TCP port
//! whose working folder is in one of the project's folders, as a browser tab
//! with nothing open offers them. Read with `lsof`, which macOS has.
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct DevServer {
    pub port: u16,
    /// The process's name, as `lsof` gives it (`node`, `python3.12`…).
    pub command: String,
    /// The folder it runs in.
    pub dir: PathBuf,
}

/// Listening ports by process, from `lsof -F pcn` output: `p` starts a
/// process, `c` names it, `n` is an address such as `*:5173` or `127.0.0.1:3000`.
fn listeners(output: &str) -> BTreeMap<u32, (String, Vec<u16>)> {
    let mut found: BTreeMap<u32, (String, Vec<u16>)> = BTreeMap::new();
    let mut pid = None;
    for line in output.lines() {
        let (tag, value) = line.split_at(line.len().min(1));
        match tag {
            "p" => pid = value.parse().ok(),
            "c" => {
                if let Some(pid) = pid {
                    found.entry(pid).or_default().0 = value.to_string();
                }
            }
            "n" => {
                let port = value.rsplit(':').next().and_then(|p| p.parse().ok());
                if let (Some(pid), Some(port)) = (pid, port) {
                    let ports = &mut found.entry(pid).or_default().1;
                    if !ports.contains(&port) {
                        ports.push(port);
                    }
                }
            }
            _ => {}
        }
    }
    found
}

/// Working folders by process, from `lsof -d cwd -F pn` output.
fn folders(output: &str) -> BTreeMap<u32, PathBuf> {
    let mut found = BTreeMap::new();
    let mut pid = None;
    for line in output.lines() {
        let (tag, value) = line.split_at(line.len().min(1));
        match tag {
            "p" => pid = value.parse().ok(),
            "n" => {
                if let Some(pid) = pid {
                    found.insert(pid, PathBuf::from(value));
                }
            }
            _ => {}
        }
    }
    found
}

/// Which listeners run in one of `roots`, by port.
fn match_servers(listening: BTreeMap<u32, (String, Vec<u16>)>, cwds: &BTreeMap<u32, PathBuf>, roots: &[PathBuf]) -> Vec<DevServer> {
    let mut servers: Vec<DevServer> = listening
        .into_iter()
        .filter_map(|(pid, (command, ports))| {
            let dir = cwds.get(&pid)?;
            roots.iter().any(|r| dir.starts_with(r)).then(|| ports.into_iter().map(move |port| DevServer { port, command: command.clone(), dir: dir.clone() }))
        })
        .flatten()
        .collect();
    servers.sort_by_key(|s| s.port);
    servers.dedup_by_key(|s| s.port);
    servers
}

fn lsof(args: &[&str]) -> Option<String> {
    let out = Command::new("lsof").args(args).output().ok()?;
    // lsof exits 1 when some of what it was asked about has gone: what it found still counts.
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The dev servers running in `roots`, other than this app. Blocks for a
/// moment: call it off the main thread.
pub(super) fn dev_servers(roots: &[PathBuf]) -> Vec<DevServer> {
    let roots: Vec<PathBuf> = roots.iter().map(|r| r.canonicalize().unwrap_or_else(|_| r.clone())).collect();
    let Some(output) = lsof(&["-nP", "-iTCP", "-sTCP:LISTEN", "-F", "pcn"]) else { return Vec::new() };
    let mut listening = listeners(&output);
    listening.remove(&std::process::id());
    if listening.is_empty() {
        return Vec::new();
    }
    let pids = listening.keys().map(u32::to_string).collect::<Vec<_>>().join(",");
    let cwds = lsof(&["-a", "-p", &pids, "-d", "cwd", "-F", "pn"]).map(|o| folders(&o)).unwrap_or_default();
    match_servers(listening, &cwds, &roots)
}

/// Where a server runs, for its button: the folder within the project.
pub(super) fn place(server: &DevServer, roots: &[PathBuf]) -> String {
    roots
        .iter()
        .find_map(|r| {
            let r = r.canonicalize().unwrap_or_else(|_| r.clone());
            server.dir.strip_prefix(&r).ok().map(|rel| {
                let name = r.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                if rel.as_os_str().is_empty() { name } else { Path::new(&name).join(rel).to_string_lossy().into_owned() }
            })
        })
        .unwrap_or_else(|| server.dir.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_lsof() {
        let listening = listeners("p100\ncnode\nf23\nn*:5173\nf24\nn[::1]:5173\np200\ncpython3\nn127.0.0.1:8000\np300\ncpostgres\nn*:5432\n");
        assert_eq!(listening[&100], ("node".to_string(), vec![5173]));
        assert_eq!(listening[&200].1, vec![8000]);
        let cwds = folders("p100\nfcwd\nn/work/app/web\np200\nfcwd\nn/work/app\np300\nfcwd\nn/usr/local/var\n");
        let servers = match_servers(listening, &cwds, &[PathBuf::from("/work/app")]);
        assert_eq!(servers.iter().map(|s| (s.port, s.command.as_str())).collect::<Vec<_>>(), [(5173, "node"), (8000, "python3")]);
        assert_eq!(place(&servers[0], &[PathBuf::from("/work/app")]), "app/web");
    }

    #[test]
    fn finds_a_server_running_in_the_project() {
        let dir = std::env::temp_dir().join(format!("chat-dev-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let Ok(mut server) = Command::new("python3").args(["-m", "http.server", &port.to_string(), "--bind", "127.0.0.1"]).current_dir(&dir).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn() else {
            return; // No Python here: nothing to run.
        };
        let started = std::time::Instant::now();
        let mut found = Vec::new();
        while started.elapsed() < std::time::Duration::from_secs(10) && !found.iter().any(|s: &DevServer| s.port == port) {
            std::thread::sleep(std::time::Duration::from_millis(200));
            found = dev_servers(&[dir.clone()]);
        }
        let _ = server.kill();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(found.iter().any(|s| s.port == port && s.command.to_lowercase().starts_with("python")), "{found:?}");
        // Elsewhere, it isn't offered.
        assert!(dev_servers(&[PathBuf::from("/nonexistent")]).is_empty());
    }
}
