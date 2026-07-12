#[repr(C)]
#[derive(Clone, Copy)]
pub struct Contributor {
    pub amount: [u8,8]
}

impl Contributor {
    pub const LEN: usize = 8;

    pub fn from_bytes(data: &[u8]) -> &Self {
        unsafe { &*(data.as_ptr() as *const Self)}
    }

    pub fn from_bytes_mut(data: &mut [u8]) -> &mut Self {
        unsafe { &mut *(data.as_mut_ptr() as *mut Self )}
    }

    pub fn amount(&self) -> u64 {
        u64::from_le_bytes(self.amount)
    }

    pub fn set_amount(&mut self, amount:u64) {
        self.amount = amount.to_le_bytes();
    }
}
