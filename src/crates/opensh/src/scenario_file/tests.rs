use super::*;
use clap::Parser;

#[test]
fn parses_settings_comments_and_entries() {
    let f = parse(
        "# a comment\n\
         data gwx\n\
         mission some/path.mis   # trailing comment\n\
         seconds 600\nseed 7\ndump-every 30\n\
         t=0:telegraph slow\n\
         t=5..10:expect eventually unit 3 alive\n",
    )
    .unwrap();
    assert_eq!(f.data, ["gwx"]);
    assert_eq!(f.mission.as_deref(), Some("some/path.mis"));
    assert_eq!(
        (f.seconds, f.seed, f.dump_every),
        (Some(600.0), Some(7), Some(30.0))
    );
    assert_eq!(f.script.len(), 2);
    assert!(f.script[1].starts_with("t=5..10:expect"));
}

#[test]
fn a_hash_inside_a_word_is_no_comment() {
    assert_eq!(uncomment("note a#b # c"), "note a#b");
}

#[test]
fn rejects_bad_files() {
    assert!(parse("seconds\n").is_err());
    assert!(parse("seconds x\n").is_err());
    assert!(parse("seconds 1\nseconds 2\n").is_err());
    assert!(parse("mission a\nscenario b\n").is_err());
}

#[test]
fn data_words_name_the_environment_and_other_words_are_paths() {
    assert_eq!(data_root("some/dir").unwrap(), PathBuf::from("some/dir"));
}

#[test]
fn the_command_line_wins_and_a_script_is_appended() {
    let mut args = Args::parse_from(["opensh", "--seed", "3", "--script", "t=1:depth 20"]);
    let f = parse("seconds 60\nseed 9\nscenario escort\nt=0:telegraph full\n").unwrap();
    f.apply(&mut args, &|name| name == "seed").unwrap();
    assert_eq!(args.seed, 3);
    assert_eq!(args.seconds, Some(60.0));
    assert_eq!(args.scenario.as_deref(), Some("escort"));
    assert_eq!(
        args.script.as_deref(),
        Some("t=0:telegraph full\nt=1:depth 20")
    );
}

#[test]
fn a_file_without_a_length_is_refused() {
    let mut args = Args::parse_from(["opensh"]);
    assert!(
        parse("seed 1\n")
            .unwrap()
            .apply(&mut args, &|_| false)
            .is_err()
    );
}
