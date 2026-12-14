//! The published Docker image tells Krake it runs in a container, so the
//! update banner says "pull the new image" instead of claiming the release
//! has no download for the platform (`updater::detect_distribution`).

/// The instructions of the image's last stage, the one that is shipped.
fn runtime_stage() -> String {
    let dockerfile = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docker/Dockerfile"),
    )
    .expect("docker/Dockerfile");
    let start = dockerfile
        .match_indices("\nFROM ")
        .last()
        .map(|(i, _)| i)
        .expect("a FROM line");
    dockerfile[start..].to_string()
}

#[test]
fn the_runtime_image_marks_itself_as_docker() {
    let stage = runtime_stage();
    assert!(
        stage
            .lines()
            .any(|line| line.trim().starts_with("ENV KRAKE_DOCKER=")),
        "the shipped stage must set KRAKE_DOCKER:\n{stage}"
    );
}
