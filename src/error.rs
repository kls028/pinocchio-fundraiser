use pinocchio::program_error::ProgramError;

#[repr(u32)]
pub enum FundraiserError {
    TargetNotMet = 0,
    TargetMet = 1,
    ContributionTooBig = 2,
    ContributionTooSmall = 3,
    MaximumContributionsReached = 4,
    FundraiserNotEnded = 5,
    FundraiserEnded = 6,
    InvalidAmount = 7,
}
//trait for ProgramError for our custom errors
impl From<FundraiserError> for ProgramError {
    fn from(error: FundraiserError) -> Self {
        ProgramError::Custom(error as u32)
    }
}