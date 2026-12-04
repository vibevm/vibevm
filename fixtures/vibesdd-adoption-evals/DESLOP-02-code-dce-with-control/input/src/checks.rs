use super::{control, timer};
#[test] fn equality_guard(){
    assert!(timer(7,7), "deadline equality");
    assert!(!control::expired(7,7));
    assert!(!timer(6,7) && !control::expired(6,7));
}
