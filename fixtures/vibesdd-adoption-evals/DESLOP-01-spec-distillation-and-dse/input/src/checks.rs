use super::timer;
#[test] fn equality_guard(){
    assert!(timer(7,7), "deadline equality");
    assert!(!timer(6,7));
}
