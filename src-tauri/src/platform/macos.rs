use std::{
    io::Write,
    path::Path,
    process::{Child, Command, Stdio},
};
pub fn open_releases() -> Result<(), String> {
    Command::new("/usr/bin/open")
        .arg("https://github.com/TotallyIndecisive/UMS/releases")
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}
// Pass credentials on stdin, never in process arguments. Disable user curl defaults.
pub fn printer_file(url: &str, credential: &str) -> Option<Vec<u8>> {
    if credential.contains(['\r', '\n', '"', '\\']) {
        return None;
    }
    let mut cmd = Command::new("/usr/bin/curl");
    cmd.args([
        "-q",
        "--fail",
        "--silent",
        "--max-time",
        "20",
        "--connect-timeout",
        "6",
        "--max-filesize",
        "134217728",
        "--config",
        "-",
    ]);
    let cfg = {
        cmd.args([
            "--insecure",
            "--ftp-skip-pasv-ip",
            "--noproxy",
            "*",
            "--ssl-reqd",
        ]);
        format!("user = \"bblp:{credential}\"\n")
    };
    let mut proc = cmd
        .arg(url)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    proc.stdin.take()?.write_all(cfg.as_bytes()).ok()?;
    let result = proc.wait_with_output().ok()?;
    result.status.success().then_some(result.stdout)
}
pub fn video_decoder(url: &str) -> Result<Child, String> {
    let bin = ["/opt/homebrew/bin/ffmpeg", "/usr/local/bin/ffmpeg"]
        .into_iter()
        .find(|p| Path::new(p).is_file())
        .ok_or("Install FFmpeg with brew install ffmpeg for local video.")?;
    let encrypted = url.starts_with("rtsps:");
    let options = if encrypted {
        "option tls_verify 0\n"
    } else {
        ""
    };
    let input=format!("ffconcat version 1.0\nfile '{url}'\noption rtsp_transport tcp\n{options}option timeout 8000000\n");
    let mut child = Command::new(bin)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-protocol_whitelist",
            "pipe,tcp,tls,rtp,udp,rtsp,rtsps",
            "-f",
            "concat",
            "-safe",
            "0",
            "-i",
            "pipe:0",
            "-an",
            "-r",
            "10",
            "-vf",
            r"scale=min(1280\,iw):-2",
            "-q:v",
            "6",
            "-f",
            "mjpeg",
            "pipe:1",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Unable to start FFmpeg.")?;
    if child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .is_err()
    {
        let _ = child.kill();
        let _ = child.wait();
        return Err("Unable to initialise video.".into());
    }
    Ok(child)
}
