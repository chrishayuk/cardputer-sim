//! Path-escape protection tests for `SdMount::resolve`.
//!
//! The simulator's SD card is backed by a host directory. Firmware-side
//! paths must not be able to read or write files outside that directory
//! via `..` traversal — this is the integrity contract for `resolve`.

use std::fs;
use std::path::PathBuf;

use cardsim_core::SdMount;

struct TmpDir {
    path: PathBuf,
}

impl TmpDir {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "cardsim-sd-{}-{}-{}",
            label,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self { path }
    }
}

impl Drop for TmpDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[test]
fn normal_filename_resolves_inside_mount() {
    let tmp = TmpDir::new("normal");
    let mount = SdMount::new(tmp.path.clone()).unwrap();
    let resolved = mount.resolve("file.txt").unwrap();
    assert!(resolved.starts_with(&mount.root));
    assert_eq!(resolved.file_name().unwrap(), "file.txt");
}

#[test]
fn leading_slash_is_stripped() {
    let tmp = TmpDir::new("leading-slash");
    let mount = SdMount::new(tmp.path.clone()).unwrap();
    let a = mount.resolve("file.txt").unwrap();
    let b = mount.resolve("/file.txt").unwrap();
    assert_eq!(a, b);
}

#[test]
fn sd_prefix_is_stripped() {
    let tmp = TmpDir::new("sd-prefix");
    let mount = SdMount::new(tmp.path.clone()).unwrap();
    // `/sd/foo.txt` is the M5 firmware convention.
    let with_prefix = mount.resolve("/sd/foo.txt").unwrap();
    let plain = mount.resolve("foo.txt").unwrap();
    assert_eq!(with_prefix, plain);
}

#[test]
fn parent_traversal_is_rejected() {
    let tmp = TmpDir::new("traversal");
    let mount = SdMount::new(tmp.path.clone()).unwrap();
    // `../escape` would land in tmp.path.parent() — outside the mount.
    assert!(mount.resolve("../escape").is_none());
    // Deeper escapes are likewise rejected.
    assert!(mount.resolve("../../../etc/passwd").is_none());
}

#[test]
fn nested_traversal_with_real_subdir_is_rejected() {
    let tmp = TmpDir::new("nested-traversal");
    fs::create_dir_all(tmp.path.join("subdir")).unwrap();
    let mount = SdMount::new(tmp.path.clone()).unwrap();

    // `subdir/../inside.txt` is fine — net path stays inside the mount.
    let inside = mount.resolve("subdir/../inside.txt").unwrap();
    assert!(inside.starts_with(&mount.root));

    // `subdir/../../outside.txt` lands one level above the mount → rejected.
    assert!(mount.resolve("subdir/../../outside.txt").is_none());
}

#[test]
fn resolve_requires_parent_to_exist() {
    // Resolve canonicalizes the parent dir, which means the parent must
    // already exist on disk. This is a known limitation and consumers
    // (SimSd::write etc.) work around it by pre-creating directories.
    let tmp = TmpDir::new("nonexistent-parent");
    let mount = SdMount::new(tmp.path.clone()).unwrap();
    // The mount root itself was created, so a file directly in it works.
    assert!(mount.resolve("ok.txt").is_some());
    // But "nonexistent/file.txt" fails because nonexistent/ doesn't exist
    // and canonicalize on it returns ErrorKind::NotFound.
    assert!(mount.resolve("nonexistent/file.txt").is_none());
}

#[test]
fn paths_via_symlink_outside_root_are_rejected() {
    // Build a real out-of-root dir, then symlink it into the mount.
    // `resolve("link/file")` would canonicalize through the symlink, landing
    // outside the mount root → must be rejected.
    #[cfg(unix)]
    {
        let tmp = TmpDir::new("symlink");
        let outside = TmpDir::new("symlink-outside");
        let link = tmp.path.join("link");
        std::os::unix::fs::symlink(&outside.path, &link).unwrap();

        let mount = SdMount::new(tmp.path.clone()).unwrap();
        // The symlink's parent (the link dir itself, after canonicalize)
        // resolves to outside.path → starts_with(mount.root) is false.
        assert!(mount.resolve("link/file.txt").is_none());
    }
}
