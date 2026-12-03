use super::{create_dir, new_file, protect_dir, protect_file, replace_file};
use std::{fs, io::Write};

/// Who may open it: `700`-style bits, or the Windows access list as text.
#[cfg(unix)]
fn access(path: &std::path::Path) -> String {
    use std::os::unix::fs::PermissionsExt;
    let mode = fs::metadata(path).unwrap().permissions().mode();
    format!("{:o}", mode & 0o777)
}

#[cfg(windows)]
fn access(path: &std::path::Path) -> String {
    // .NET itself, as ids: names differ between languages, and `Get-Acl`
    // needs a module that is not always there.
    let kind = if path.is_dir() { "Directory" } else { "File" };
    let script = format!(
        "$list = [System.IO.{kind}]::GetAccessControl('{}'); \
         $list.AreAccessRulesProtected; \
         foreach ($rule in $list.GetAccessRules($true, $true, [System.Security.Principal.SecurityIdentifier])) \
         {{ $rule.IdentityReference.Value }}",
        path.display()
    );
    let output = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .env_remove("PSModulePath")
        .output()
        .unwrap();
    assert!(
        output.status.success() && output.stderr.is_empty(),
        "{output:?}"
    );
    let mut lines: Vec<String> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|line| line.trim().to_owned())
        .filter(|line| !line.is_empty())
        .collect();
    // First whether nothing is inherited from the folder above.
    assert_eq!(lines.remove(0), "True", "inherits: {output:?}");
    lines.sort();
    lines.dedup();
    lines.join(" ")
}

#[cfg(unix)]
fn private(dir: bool) -> String {
    if dir { "700".into() } else { "600".into() }
}

#[cfg(windows)]
fn private(_dir: bool) -> String {
    // `S-1-5-18` is the system itself.
    let mut ids = vec!["S-1-5-18".to_owned(), super::imp::user_sid().unwrap()];
    ids.sort();
    ids.dedup();
    ids.join(" ")
}

#[test]
fn new_files_and_folders_are_for_the_user_only() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("dir");
    create_dir(&dir).unwrap();
    assert_eq!(access(&dir), private(true));
    assert!(create_dir(&dir).is_err());

    let file = root.path().join("file");
    new_file(&file).unwrap().write_all(b"one").unwrap();
    assert_eq!(access(&file), private(false));
    assert!(new_file(&file).is_err());
    replace_file(&file).unwrap().write_all(b"two").unwrap();
    assert_eq!(fs::read(&file).unwrap(), b"two");
    assert_eq!(access(&file), private(false));

    let other = root.path().join("other");
    replace_file(&other).unwrap().write_all(b"x").unwrap();
    assert_eq!(access(&other), private(false));
}

#[test]
fn what_is_there_can_be_protected() {
    let root = tempfile::tempdir().unwrap();
    let (dir, file) = (root.path().join("dir"), root.path().join("file"));
    fs::create_dir(&dir).unwrap();
    fs::write(&file, "x").unwrap();
    protect_dir(&dir).unwrap();
    protect_file(&file).unwrap();
    assert_eq!(access(&dir), private(true));
    assert_eq!(access(&file), private(false));
    // Still ours to use.
    assert_eq!(fs::read(&file).unwrap(), b"x");
    fs::write(dir.join("inside"), "y").unwrap();
    assert!(protect_file(&root.path().join("missing")).is_err());
}
