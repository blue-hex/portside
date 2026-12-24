use std::path::Path;

const MARKERS: [&str; 6] = [
    ".git",
    "Cargo.toml",
    "package.json",
    "composer.json",
    "go.mod",
    "pyproject.toml",
];

/// The folder name of the nearest project holding `cwd`, never `home` or the root.
pub fn project_name(cwd: &Path, home: Option<&Path>) -> Option<String> {
    cwd.ancestors()
        .take_while(|dir| Some(*dir) != home && dir.parent().is_some())
        .find(|dir| MARKERS.iter().any(|m| dir.join(m).exists()))
        .and_then(|dir| dir.file_name())
        .map(|name| name.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn names_the_nearest_project_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        let cwd = home.join("my-shop/src");
        fs::create_dir_all(&cwd).unwrap();
        fs::write(home.join("my-shop/package.json"), "{}").unwrap();
        assert_eq!(project_name(&cwd, Some(&home)), Some("my-shop".into()));
    }

    #[test]
    fn never_names_home_or_root() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        fs::create_dir_all(home.join(".git")).unwrap();
        assert_eq!(project_name(&home, Some(&home)), None);
        assert_eq!(project_name(Path::new("/"), None), None);
    }
}
