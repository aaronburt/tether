use std::{ffi::OsString, path::PathBuf};

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Launch {
    pub profile: Option<String>,
    pub hidden: bool,
    pub files: Vec<PathBuf>,
}

impl Launch {
    pub fn read(words: impl IntoIterator<Item = OsString>) -> Self {
        let mut launch = Self::default();
        let mut words = words.into_iter();
        while let Some(word) = words.next() {
            match word.to_str() {
                Some("--profile") => {
                    let name = words.next().unwrap_or_default();
                    launch.profile = Some(name.to_string_lossy().into_owned());
                }
                Some("--minimized") => launch.hidden = true,
                Some("--send") => launch.files = words.by_ref().map(PathBuf::from).collect(),
                _ => {}
            }
        }
        launch
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(words: &[&str]) -> Launch {
        Launch::read(words.iter().map(OsString::from))
    }

    #[test]
    fn every_word_after_send_is_a_file() {
        let launch = read(&[
            "--profile",
            "stage",
            "--send",
            r"C:\My files\a & b.txt",
            "--minimized",
            "--profile",
        ]);
        assert_eq!(launch.profile.as_deref(), Some("stage"));
        assert!(!launch.hidden);
        assert_eq!(
            launch.files,
            [r"C:\My files\a & b.txt", "--minimized", "--profile"].map(PathBuf::from)
        );
    }

    #[test]
    fn starting_without_files_sends_none() {
        assert_eq!(read(&[]), Launch::default());
        assert_eq!(read(&["--send"]), Launch::default());
        let launch = read(&[r"C:\a.txt", "--minimized"]);
        assert!(launch.hidden && launch.files.is_empty());
    }

    #[test]
    fn a_profile_without_a_name_is_kept_to_be_refused() {
        assert_eq!(read(&["--profile"]).profile.as_deref(), Some(""));
    }

    #[cfg(unix)]
    #[test]
    fn a_file_name_that_is_not_text_is_kept_as_it_is() {
        use std::os::unix::ffi::OsStringExt;

        let odd = OsString::from_vec(vec![b'/', 0xff]);
        let launch = Launch::read([OsString::from("--send"), odd.clone()]);
        assert_eq!(launch.files, [PathBuf::from(odd)]);
    }
}
