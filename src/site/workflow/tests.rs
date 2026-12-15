//! Tests for the GitHub Pages workflow.

use super::*;
use crate::testing::put;

/// The workflow for `branch`, read as YAML.
fn yaml(branch: &str) -> serde_norway::Value {
    serde_norway::from_str(&text(branch).unwrap()).unwrap()
}

#[test]
fn test_text_is_a_workflow_that_builds_and_publishes() {
    let text = text("main").unwrap();
    assert!(text.starts_with(MARKER), "{text}");
    for placeholder in ["@BRANCH@", "@REPOSITORY@", "@MANIFEST@"] {
        assert!(!text.contains(placeholder), "{placeholder}");
    }
    let yaml = yaml("main");
    let steps = yaml["jobs"]["build"]["steps"].as_sequence().unwrap();
    let runs: Vec<&str> = steps
        .iter()
        .filter_map(|step| step["run"].as_str())
        .collect();
    let build = "vitae --data . --no-hooks site build --no-pdf --out _site";
    assert!(runs.contains(&build), "{runs:?}");
    let manifest = format!("rm -f _site/{}", crate::site::write::MANIFEST);
    assert!(runs.contains(&manifest.as_str()), "{runs:?}");
    assert!(text.contains(&format!("--git {} --rev \"$REV\"", crate::site::REPOSITORY)));
    let deploy = &yaml["jobs"]["deploy"]["steps"][0]["uses"];
    assert_eq!(deploy.as_str(), Some("actions/deploy-pages@v5"));
}

#[test]
fn test_text_keeps_a_branch_name_a_string() {
    for branch in [
        "main",
        "2026",
        "1.0",
        "null",
        "true",
        "0x1f",
        "release/2026",
    ] {
        let yaml = yaml(branch);
        assert_eq!(
            yaml["on"]["push"]["branches"][0].as_str(),
            Some(branch),
            "{branch}"
        );
    }
}

#[test]
fn test_text_takes_only_a_plain_branch_name() {
    let bad = [
        "", "-x", "/x", "x/", "a//b", ".x", "a/.b", "x.", "x.lock", "a..b", "main]", "a b", "x\ny",
        "it's", "${{ x }}",
    ];
    for name in bad {
        assert!(text(name).is_err(), "{name:?}");
    }
}

#[test]
fn test_text_keeps_expressions_out_of_shells_and_pages_rights_on_deploy() {
    let yaml = yaml("main");
    for job in ["build", "deploy"] {
        for step in yaml["jobs"][job]["steps"].as_sequence().unwrap() {
            let run = step["run"].as_str().unwrap_or_default();
            assert!(!run.contains("${{"), "{run}");
        }
    }
    let checkout = &yaml["jobs"]["build"]["steps"][0];
    assert_eq!(
        checkout["with"]["persist-credentials"].as_bool(),
        Some(false)
    );
    assert!(yaml["permissions"]["pages"].is_null());
    let deploy = &yaml["jobs"]["deploy"]["permissions"];
    assert_eq!(deploy["id-token"].as_str(), Some("write"));
}

#[test]
fn test_branch_reads_the_repository_or_defaults_to_main() {
    let (_dir, store) = crate::testing::folder();
    assert_eq!(branch(&store), BRANCH);
    put(&store, ".git/HEAD", "ref: refs/heads/master\n");
    assert_eq!(branch(&store), "master");
    put(
        &store,
        ".git/HEAD",
        "0123456789abcdef0123456789abcdef01234567\n",
    );
    assert_eq!(branch(&store), BRANCH, "a detached head names no branch");
}

#[test]
fn test_private_unlisted_sees_a_private_file_git_would_publish() {
    let (_dir, store) = crate::testing::folder();
    assert!(!private_unlisted(&store), "no private.yml");
    put(&store, "private.yml", "phone: 555-0100\n");
    assert!(private_unlisted(&store));
    put(&store, ".gitignore", "/out/\n/private.yml\n");
    assert!(!private_unlisted(&store));
}

#[test]
fn test_install_creates_updates_and_keeps_a_workflow_of_yours() {
    let (_dir, store) = crate::testing::folder();
    assert_eq!(install(&store, "main").unwrap(), Installed::Created);
    assert_eq!(install(&store, "main").unwrap(), Installed::Unchanged);
    assert_eq!(install(&store, "trunk").unwrap(), Installed::Updated);
    let written = std::fs::read_to_string(store.path(FILE)).unwrap();
    assert!(written.contains("branches: ['trunk']"));
    put(&store, FILE, "name: Mine\n");
    let err = install(&store, "main").unwrap_err().to_string();
    assert!(err.contains("a workflow of yours"), "{err}");
    assert_eq!(
        std::fs::read_to_string(store.path(FILE)).unwrap(),
        "name: Mine\n"
    );
}

#[test]
fn test_install_keeps_a_workflow_without_its_first_line() {
    let (_dir, store) = crate::testing::folder();
    install(&store, "main").unwrap();
    let edited = text("main").unwrap().split_once('\n').unwrap().1.to_owned();
    put(&store, FILE, &edited);
    assert!(install(&store, "trunk").is_err());
    assert_eq!(std::fs::read_to_string(store.path(FILE)).unwrap(), edited);
}

#[test]
fn test_install_refuses_a_missing_folder() {
    let dir = tempfile::tempdir().unwrap();
    let missing = Store::new(dir.path().join("cv"));
    let err = install(&missing, "main").unwrap_err().to_string();
    assert!(err.contains("does not exist"), "{err}");
}

#[test]
fn test_install_refuses_a_folder_inside_a_repository() {
    let repo = tempfile::tempdir().unwrap();
    std::fs::create_dir(repo.path().join(".git")).unwrap();
    let data = repo.path().join("cv");
    std::fs::create_dir(&data).unwrap();
    let store = Store::new(data.clone());
    let err = install(&store, "main").unwrap_err().to_string();
    assert!(err.contains("inside the git repository"), "{err}");
    std::fs::write(data.join(".git"), "gitdir: ../.git/modules/cv\n").unwrap();
    assert_eq!(
        install(&store, "main").unwrap(),
        Installed::Created,
        "a submodule is a root"
    );
}

#[cfg(unix)]
#[test]
fn test_install_refuses_a_link_out_of_the_folder_or_as_the_file() {
    let (_dir, store) = crate::testing::folder();
    let elsewhere = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(elsewhere.path(), store.path(".github")).unwrap();
    let err = install(&store, "main").unwrap_err().to_string();
    assert!(err.contains("symbolic link"), "{err}");
    assert!(
        std::fs::read_dir(elsewhere.path())
            .unwrap()
            .next()
            .is_none()
    );
    std::fs::remove_file(store.path(".github")).unwrap();
    let target = elsewhere.path().join("x.yml");
    std::fs::write(&target, text("main").unwrap()).unwrap();
    std::fs::create_dir_all(store.path(".github/workflows")).unwrap();
    std::os::unix::fs::symlink(&target, store.path(FILE)).unwrap();
    assert!(install(&store, "trunk").is_err());
    assert_eq!(
        std::fs::read_to_string(&target).unwrap(),
        text("main").unwrap()
    );
}
