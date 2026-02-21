// THIS IS THE FILE PATH - EDIT THIS FILE!

use anchor_lang::prelude::*;
use anchor_lang::solana_program::program::invoke;
use anchor_lang::solana_program::system_instruction;

declare_id!("CVk8RnrGTTefP9RaD21693hwHqnn9bRj41T4ThhSt3t6");

#[program]
pub mod payment_split {
    use super::*;

    /// Initialize a new payment split configuration
    pub fn initialize(
        ctx: Context<Initialize>,
        recipients: Vec<Recipient>,
        bump: u8,
    ) -> Result<()> {
        // Validate: Must have recipients
        require!(!recipients.is_empty(), ErrorCode::NoRecipients);
        
        // Validate: Max 10 recipients
        require!(recipients.len() <= 10, ErrorCode::TooManyRecipients);

        // Calculate total shares
        let total_shares: u64 = recipients.iter().map(|r| r.shares).sum();
        require!(total_shares > 0, ErrorCode::InvalidShares);

        // Check for duplicate recipients
        let mut seen = std::collections::HashSet::new();
        for recipient in &recipients {
            require!(
                seen.insert(recipient.address),
                ErrorCode::DuplicateRecipient
            );
        }

        // Store configuration
        let split_config = &mut ctx.accounts.split_config;
        split_config.authority = ctx.accounts.authority.key();
        split_config.recipients = recipients;
        split_config.total_shares = total_shares;
        split_config.bump = bump;

        msg!("Payment split initialized with {} recipients", split_config.recipients.len());
        Ok(())
    }

    /// Execute a payment split
    pub fn execute_split<'info>(
        ctx: Context<'_, '_, '_, 'info, ExecuteSplit<'info>>,
        amount: u64,
    ) -> Result<()> {
        require!(amount > 0, ErrorCode::InvalidAmount);

        let split_config = &ctx.accounts.split_config;
        let mut distributed: u64 = 0;

        // Distribute to each recipient
        for (i, recipient) in split_config.recipients.iter().enumerate() {
            // Calculate share: (amount * shares) / total_shares
            let recipient_amount = amount
                .checked_mul(recipient.shares)
                .ok_or(ErrorCode::MathOverflow)?
                .checked_div(split_config.total_shares)
                .ok_or(ErrorCode::MathOverflow)?;

            let recipient_account = &ctx.remaining_accounts[i];

            // Verify correct recipient
            require!(
                recipient_account.key() == recipient.address,
                ErrorCode::InvalidRecipient
            );

            // Transfer lamports via System Program CPI
            invoke(
                &system_instruction::transfer(
                    ctx.accounts.sender.key,
                    recipient_account.key,
                    recipient_amount,
                ),
                &[
                    ctx.accounts.sender.to_account_info().clone(),
                    recipient_account.clone(),
                    ctx.accounts.system_program.to_account_info(),
                ],
            )?;

            distributed += recipient_amount;
            msg!("Sent {} lamports to {}", recipient_amount, recipient.address);
        }

        // Handle rounding remainder — send to first recipient
        if distributed < amount {
            let remainder = amount - distributed;
            let first_recipient = &ctx.remaining_accounts[0];
            invoke(
                &system_instruction::transfer(
                    ctx.accounts.sender.key,
                    first_recipient.key,
                    remainder,
                ),
                &[
                    ctx.accounts.sender.to_account_info().clone(),
                    first_recipient.clone(),
                    ctx.accounts.system_program.to_account_info(),
                ],
            )?;
            msg!("Sent {} lamports remainder", remainder);
        }

        Ok(())
    }

    /// Update split configuration (authority only)
    pub fn update_split(
        ctx: Context<UpdateSplit>,
        new_recipients: Vec<Recipient>,
    ) -> Result<()> {
        require!(!new_recipients.is_empty(), ErrorCode::NoRecipients);
        require!(new_recipients.len() <= 10, ErrorCode::TooManyRecipients);

        let total_shares: u64 = new_recipients.iter().map(|r| r.shares).sum();
        require!(total_shares > 0, ErrorCode::InvalidShares);

        let split_config = &mut ctx.accounts.split_config;
        split_config.recipients = new_recipients;
        split_config.total_shares = total_shares;

        msg!("Split configuration updated");
        Ok(())
    }

    /// Close split and reclaim rent
    pub fn close_split(_ctx: Context<CloseSplit>) -> Result<()> {
        msg!("Split config closed, rent reclaimed");
        Ok(())
    }
}

// ====================
// ACCOUNT CONTEXTS
// ====================

#[derive(Accounts)]
#[instruction(recipients: Vec<Recipient>, bump: u8)]
pub struct Initialize<'info> {
    #[account(mut)]
    pub authority: Signer<'info>,

    #[account(
        init,
        payer = authority,
        space = SplitConfig::LEN,
        seeds = [b"split-config", authority.key().as_ref()],
        bump
    )]
    pub split_config: Account<'info, SplitConfig>,

    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct ExecuteSplit<'info> {
    #[account(mut)]
    pub sender: Signer<'info>,

    #[account(
        seeds = [b"split-config", split_config.authority.as_ref()],
        bump = split_config.bump,
    )]
    pub split_config: Account<'info, SplitConfig>,

    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct UpdateSplit<'info> {
    pub authority: Signer<'info>,

    #[account(
        mut,
        seeds = [b"split-config", authority.key().as_ref()],
        bump = split_config.bump,
        has_one = authority
    )]
    pub split_config: Account<'info, SplitConfig>,
}

#[derive(Accounts)]
pub struct CloseSplit<'info> {
    #[account(mut)]
    pub authority: Signer<'info>,

    #[account(
        mut,
        seeds = [b"split-config", authority.key().as_ref()],
        bump = split_config.bump,
        has_one = authority,
        close = authority
    )]
    pub split_config: Account<'info, SplitConfig>,
}

// ====================
// STATE STRUCTS
// ====================

#[account]
pub struct SplitConfig {
    pub authority: Pubkey,       // 32 bytes
    pub recipients: Vec<Recipient>, // 4 + (10 * 40) = 404 bytes
    pub total_shares: u64,       // 8 bytes
    pub bump: u8,                // 1 byte
}

impl SplitConfig {
    pub const LEN: usize = 8 + 32 + 4 + (10 * (32 + 8)) + 8 + 1; // Discriminator + authority + vec len + (max 10 recipients) + total_shares + bump
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone)]
pub struct Recipient {
    pub address: Pubkey,  // 32 bytes
    pub shares: u64,      // 8 bytes
}

// ====================
// ERROR CODES
// ====================

#[error_code]
pub enum ErrorCode {
    #[msg("No recipients provided")]
    NoRecipients,
    
    #[msg("Too many recipients (max 10)")]
    TooManyRecipients,
    
    #[msg("Invalid shares configuration")]
    InvalidShares,
    
    #[msg("Duplicate recipient address")]
    DuplicateRecipient,
    
    #[msg("Invalid amount")]
    InvalidAmount,
    
    #[msg("Math overflow")]
    MathOverflow,
    
    #[msg("Invalid recipient")]
    InvalidRecipient,
}