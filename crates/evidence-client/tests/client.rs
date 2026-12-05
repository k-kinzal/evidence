use std::path::{Path, PathBuf};

use evidence_client::{
    Client, Error, Extension, ExtensionCallError, Project, RegistrationError, Result as EvResult,
};

struct Root;

impl Extension for Root {
    type Request = PathBuf;
    type Response = PathBuf;
    type Error = Error;

    fn call(&self, directory: &Path, path: PathBuf) -> EvResult<PathBuf> {
        Project::open(&directory.join(path)).map(|project| project.root().to_owned())
    }
}

struct Other;

impl Extension for Other {
    type Request = PathBuf;
    type Response = PathBuf;
    type Error = Error;

    fn call(&self, directory: &Path, path: PathBuf) -> EvResult<PathBuf> {
        Ok(directory.join(path))
    }
}

struct PairCount;

impl Extension for PairCount {
    type Request = ();
    type Response = usize;
    type Error = Error;

    fn call(&self, directory: &Path, (): ()) -> EvResult<usize> {
        Ok(Project::open(directory)?.pairs().len())
    }
}

#[test]
fn dispatches_a_typed_extension_in_the_clients_directory() -> Result<(), Box<dyn std::error::Error>>
{
    let temp = tempfile::tempdir()?;
    let client = Client::new(temp.path());
    let root = client.initialize(Some(Path::new("project")), false)?;
    let nested = root.join("nested");
    std::fs::create_dir(&nested)?;
    let mut nested_client = Client::new(nested);

    // Heterogeneous typed registration directly on Client
    let root_handle = nested_client.register(Root);
    let count_handle = nested_client.register(PairCount);
    assert_eq!(nested_client.call(root_handle, PathBuf::new())?, root);
    assert_eq!(nested_client.call(count_handle, ())?, 0);

    // Homogeneous named registry on Client
    let mut extensions = client.extensions();
    let mut nested_extensions = nested_client.extensions();
    extensions.register("root", Root)?;

    assert!(matches!(
        nested_extensions.call("root", PathBuf::new()),
        Err(ExtensionCallError::NotRegistered(_))
    ));
    nested_extensions.register("root", Root)?;
    assert!(matches!(
        nested_extensions.register("root", Other),
        Err(RegistrationError::Duplicate(_))
    ));
    assert!(matches!(
        nested_extensions.register("../root", Root),
        Err(RegistrationError::InvalidName(_))
    ));
    nested_extensions.register("other", Other)?;
    assert_eq!(
        nested_extensions.call("other", "file".into())?,
        root.join("nested/file")
    );
    assert!(matches!(
        nested_extensions.call("root", "missing".into()),
        Err(ExtensionCallError::Failed(Error::Io { .. }))
    ));
    assert_eq!(extensions.call("root", "project".into())?, root);
    assert_eq!(nested_extensions.call("root", PathBuf::new())?, root);
    assert_eq!(nested_client.project()?.root(), root);
    Ok(())
}
