use pinocchio::Address;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Fundraiser{
    pub maker: Address,
    pub mint_to_raise: Address,
    pub amount_to_raise: [u8; 8],
    pub current_amount: [u8; 8],
    pub time_started: [u8; 8],
    pub duration: u8,
    pub bump: u8,
}

impl Fundraiser{
    pub const LEN: usize = 32 + 32 + 8 + 8 + 8 + 1 + 1;

    pub fn from_bytes(data: &[u8]) -> &Self {
        unsafe { &*(data.as_ptr() as *const Self)}
    }

    pub fn from_bytes_mut(data: &mut [u8]) -> &mut Self {
        unsafe { &mut *(data.as_mut_ptr() as *mut Self )}
    }

    pub fn maker(&self) -> pinocchio::Address {
        pinocchio::Address::from(self.maker)
    }

    pub fn set_maker(&mut self, maker: &pinocchio::Address) {
        self.maker.copy_from_slice(maker.as_ref());
    }

    pub fn mint_to_raise(&self) -> pinocchio::Address{
        pinocchio::Address::from(self.mint_to_raise)
    }

    pub fn set_mint_to_raise(&mut self, mint_to_raise: &pinocchio::Address) {
        self.mint_to_raise.copy_from_slice(mint_to_raise.as_ref());
    }

    pub fn amount_to_raise(&self) -> u64 {
        u64::from_le_bytes(self.amount_to_raise)
    }

    pub fn set_amount_to_raise(&mut self, amount: u64) {
        self.amount_to_raise = amount.to_le_bytes();
    }
    
    pub fn current_amount(&self) -> u64 {
        u64::from_le_bytes(self.current_amount)
    }

    pub fn set_current_amount(&mut self, amount: u64) {
        self.current_amount = amount.to_le_bytes();
    }

    pub fn time_started(&self) -> i64 {
        i64::from_le_bytes(self.time_started)
    }

    pub fn set_time_started(&mut self, time: i64){
        self.time_started = time.to_le_bytes();
    }

    pub fn duration(&self) -> u8 {
        self.duration
    }

    pub fn set_duration(&mut self, duration: u8){
        self.duration = duration;
    }

    pub fn bump(&self) -> u8 {
        self.bump
    }

    pub fn set_bump(&mut self, bump: u8){
        self.bump = bump;
    }
}