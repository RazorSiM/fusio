//! Offline curated keyboard compatibility reach.

use fusio_core::layout::ExampleBoard;
use fusio_studio::reach::{Reach, reach};
use fusio_studio::scaffold::Scaffold;

#[test]
fn reach_counts_builtin_curated_boards_offline() {
    let tkl = Scaffold::Tkl.start().outlook("X").unwrap().keyset;
    let r = reach(&tkl);
    assert_eq!(r.keyboards, ExampleBoard::ALL.len());
    assert!(r.fitting > 0 && r.fitting < r.keyboards);

    let sa = Scaffold::Sa.start().outlook("X").unwrap().keyset;
    let r_sa = reach(&sa);
    assert_eq!(r_sa.keyboards, ExampleBoard::ALL.len());
    assert!(r_sa.fitting > 0);
}

#[test]
fn a_share_is_rounded_and_none_of_none_is_none() {
    let percent = |fitting, keyboards| Reach { fitting, keyboards }.percent();
    assert_eq!((percent(333, 2431), percent(704, 2431)), (14, 29));
    assert_eq!((percent(1, 1), percent(0, 0)), (100, 0));
}
