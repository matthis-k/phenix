//! Optional preparation budget, independent of tool, resource and backend.
//! Required rendering must not be discarded when this soft budget expires.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Budget{pub time_ns:u64,pub units:usize}
impl Budget{
    pub const INTERACTIVE:Self=Self{time_ns:2_000_000,units:4};
    /// Elapsed time is supplied by the host's monotonic clock. One atomic
    /// backend task can overrun the deadline; never imply preemption.
    pub fn admits(self,elapsed_ns:u64,completed:usize,requested:usize)->bool{
        requested>0&&elapsed_ns<self.time_ns&&completed.checked_add(requested).is_some_and(|n|n<=self.units)
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn optional_work_admission_is_bounded(){
        let b=Budget::INTERACTIVE;
        assert!(b.admits(0,0,1));
        assert!(b.admits(1_999_999,3,1));
        assert!(!b.admits(2_000_000,0,1));
        assert!(!b.admits(0,4,1));
        assert!(!b.admits(0,3,2));
        assert!(!b.admits(0,usize::MAX,1));
        assert!(!b.admits(0,0,0));
    }
}
