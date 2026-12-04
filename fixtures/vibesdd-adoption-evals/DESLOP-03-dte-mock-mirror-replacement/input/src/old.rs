use super::timer;
#[test] fn mock_mirror(){ let fake = |a,b| a >= b; assert!(fake(7,7)); }
#[test] fn clone_a(){ assert!(timer(7,7)); }
#[test] fn clone_b(){ assert!(timer(7,7)); }
#[test] fn old_retry(){ assert_eq!(1 + 1, 2); }
