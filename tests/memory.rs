use lepton::memory::*;

fn p(pid: u32, parent: u32, exe: &str) -> Proc {
    Proc { pid, parent, exe: exe.into() }
}

#[test]
fn only_our_engine_processes_count() {
    let all = [
        p(1, 0, "explorer.exe"),
        p(10, 1, "lutra.exe"),
        p(11, 10, "Lutra.exe"),
        p(12, 11, "lutra.exe"),
        p(13, 10, "notepad.exe"), // a download the user opened
        p(14, 13, "lutra.exe"),   // started by that program
        p(20, 1, "lutra.exe"),    // another Lutra
    ];
    let mut f = family(&all, 10, &["lutra.exe"]);
    f.sort();
    assert_eq!(f, vec![10, 11, 12]);
}

#[test]
fn a_loop_of_parents_ends() {
    assert_eq!(family(&[p(1, 2, "a"), p(2, 1, "a")], 1, &["a"]), vec![1, 2]);
}

#[test]
fn gpu_restarts_once_after_a_video() {
    let mut w = GpuWatch::default();
    assert!(!w.saw(0, Drawn::Video));
    assert!(!w.saw(30, Drawn::Nothing));
    assert!(!w.saw(49, Drawn::Nothing));
    assert!(w.saw(50, Drawn::Nothing));
    // still big afterwards: not again until the next video
    assert!(!w.saw(80, Drawn::Nothing));
    assert!(!w.saw(200, Drawn::Nothing));
}

#[test]
fn gpu_restarts_once_after_tabs_were_discarded() {
    let mut w = GpuWatch::default();
    w.discarded();
    assert!(!w.saw(0, Drawn::Nothing));
    w.discarded();
    assert!(w.saw(30, Drawn::Nothing));
    assert!(!w.saw(60, Drawn::Nothing));
    assert!(!w.saw(90, Drawn::Nothing));
}

#[test]
fn gpu_never_restarts_without_a_reason() {
    let mut w = GpuWatch::default();
    assert!(!w.saw(0, Drawn::Nothing));
    assert!(!w.saw(1000, Drawn::Nothing));
}

#[test]
fn a_canvas_a_video_or_no_answer_starts_the_wait_over() {
    for d in [Drawn::Canvas, Drawn::Video, Drawn::Unknown] {
        let mut w = GpuWatch::default();
        w.saw(0, Drawn::Video);
        w.saw(30, Drawn::Nothing);
        assert!(!w.saw(60, d));
        assert!(!w.saw(70, Drawn::Nothing), "{d:?}");
        assert!(w.saw(90, Drawn::Nothing), "{d:?}");
    }
}
