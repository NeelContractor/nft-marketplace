#![allow(unexpected_cfgs)]

use anchor_lang::prelude::*;
use anchor_spl::{
    associated_token::AssociatedToken, 
    metadata::{MasterEditionAccount, Metadata, MetadataAccount}, 
    token_interface::{Mint, TokenAccount, TokenInterface, TransferChecked, transfer_checked},
    token::{CloseAccount, MintTo, close_account, mint_to}
};

declare_id!("CB7zCiUkaZ4McySeCMeTmuuFD8eQNP7qQEaafK3cgy8z");

#[program]
pub mod practice {

    use super::*;

    pub fn initialize(ctx: Context<Initialize>, name: String, fee: u16) -> Result<()> {
        ctx.accounts.marketplace.set_inner(Marketplace { 
            admin: ctx.accounts.admin.key(), 
            name, 
            fee, 
            treasury_bump: ctx.bumps.treasury, 
            rewards_bump: ctx.bumps.reward_mint, 
            bump: ctx.bumps.marketplace
        });
        
        Ok(())
    }

    pub fn list(ctx: Context<List>, price: u64) -> Result<()> {
        ctx.accounts.listing.set_inner(Listing { 
            maker: ctx.accounts.maker.key(), 
            maker_mint: ctx.accounts.maker_mint.key(), 
            price, 
            bump: ctx.bumps.listing
        });

        let cpi_program = ctx.accounts.token_program.to_account_info();
        let cpi_accounts = TransferChecked {
            from: ctx.accounts.maker_ata.to_account_info(),
            to: ctx.accounts.vault.to_account_info(),
            mint: ctx.accounts.maker_mint.to_account_info(),
            authority: ctx.accounts.maker.to_account_info()
        };
        let cpi_ctx = CpiContext::new(cpi_program, cpi_accounts);
        transfer_checked(cpi_ctx, 1, ctx.accounts.maker_mint.decimals)?;
        
        Ok(())
    }

    /// First part of purchase: transfer SOL and NFT
    pub fn purchase_transfer(ctx: Context<PurchaseTransfer>) -> Result<()> {
        // Transfer SOL from taker to maker
        let marketplace_fee = (ctx.accounts.marketplace.fee as u64)
            .checked_mul(ctx.accounts.listing.price)
            .unwrap()
            .checked_div(10000_u64)
            .unwrap();
        
        let cpi_program = ctx.accounts.system_program.to_account_info();
        
        // Transfer to maker (price minus fee)
        let cpi_accounts = anchor_lang::system_program::Transfer {
            from: ctx.accounts.taker.to_account_info(),
            to: ctx.accounts.maker.to_account_info()
        };
        let cpi_ctx = CpiContext::new(cpi_program.clone(), cpi_accounts);
        let amount = ctx.accounts.listing.price.checked_sub(marketplace_fee).unwrap();
        anchor_lang::system_program::transfer(cpi_ctx, amount)?;

        // Transfer fee to platform
        let cpi_accounts = anchor_lang::system_program::Transfer {
            from: ctx.accounts.taker.to_account_info(),
            to: ctx.accounts.treasury.to_account_info()
        };
        let cpi_ctx = CpiContext::new(cpi_program, cpi_accounts);
        anchor_lang::system_program::transfer(cpi_ctx, marketplace_fee)?;

        // Transfer NFT from vault to taker
        let cpi_program = ctx.accounts.token_program.to_account_info();
        let cpi_accounts = TransferChecked {
            from: ctx.accounts.vault.to_account_info(),
            to: ctx.accounts.taker_ata.to_account_info(),
            mint: ctx.accounts.maker_mint.to_account_info(),
            authority: ctx.accounts.listing.to_account_info()
        };
        
        let marketplace_key = ctx.accounts.marketplace.key();
        let maker_mint_key = ctx.accounts.maker_mint.key();
        let listing_seeds: &[&[u8]; 3] = &[
            marketplace_key.as_ref(),
            maker_mint_key.as_ref(),
            &[ctx.accounts.listing.bump]
        ];
        let listing_signer_seeds = &[&listing_seeds[..]];

        let cpi_ctx = CpiContext::new_with_signer(cpi_program.clone(), cpi_accounts, listing_signer_seeds);
        transfer_checked(cpi_ctx, 1, ctx.accounts.maker_mint.decimals)?;

        // Close the vault
        let close_accounts = CloseAccount {
            account: ctx.accounts.vault.to_account_info(),
            destination: ctx.accounts.maker.to_account_info(),
            authority: ctx.accounts.listing.to_account_info()
        };

        let cpi_ctx = CpiContext::new_with_signer(cpi_program, close_accounts, listing_signer_seeds);
        close_account(cpi_ctx)?;
        
        Ok(())
    }

    /// Second part of purchase: mint rewards and close listing
    pub fn purchase_rewards(ctx: Context<PurchaseRewards>) -> Result<()> {
        let cpi_program = ctx.accounts.token_program.to_account_info();
        
        // Mint rewards to maker
        let mint_accounts = MintTo {
            mint: ctx.accounts.reward_mint.to_account_info(),
            to: ctx.accounts.maker_rewards_ata.to_account_info(),
            authority: ctx.accounts.marketplace.to_account_info()
        };
        
        let marketplace_seeds = &[
            b"marketplace",
            ctx.accounts.marketplace.name.as_str().as_bytes(),
            &[ctx.accounts.marketplace.bump]
        ];
        let marketplace_signer_seeds = &[&marketplace_seeds[..]];

        let cpi_ctx = CpiContext::new_with_signer(cpi_program.clone(), mint_accounts, marketplace_signer_seeds);
        mint_to(cpi_ctx, ctx.accounts.listing.price)?;

        // Mint rewards to taker
        let mint_accounts = MintTo {
            mint: ctx.accounts.reward_mint.to_account_info(),
            to: ctx.accounts.taker_rewards_ata.to_account_info(),
            authority: ctx.accounts.marketplace.to_account_info()
        };
        
        let cpi_ctx = CpiContext::new_with_signer(cpi_program, mint_accounts, marketplace_signer_seeds);
        mint_to(cpi_ctx, ctx.accounts.listing.price)?;
        
        Ok(())
    }

    pub fn delist(ctx: Context<Delist>) -> Result<()> {
        let cpi_program = ctx.accounts.token_program.to_account_info();

        let cpi_accounts = TransferChecked {
            from: ctx.accounts.vault.to_account_info(),
            to: ctx.accounts.maker_ata.to_account_info(),
            mint: ctx.accounts.maker_mint.to_account_info(),
            authority: ctx.accounts.listing.to_account_info()
        };
        let marketplace_key = ctx.accounts.marketplace.key();
        let maker_mint_key = ctx.accounts.maker_mint.key();
        let seeds = &[
            marketplace_key.as_ref(),
            maker_mint_key.as_ref(),
            &[ctx.accounts.listing.bump]
        ];
        let signer_seeds = &[&seeds[..]];
        let cpi_ctx = CpiContext::new_with_signer(cpi_program.clone(), cpi_accounts, signer_seeds);
        transfer_checked(cpi_ctx, 1, ctx.accounts.maker_mint.decimals)?;

        let close_accounts = CloseAccount {
            account: ctx.accounts.vault.to_account_info(),
            destination: ctx.accounts.maker.to_account_info(),
            authority: ctx.accounts.listing.to_account_info()
        };
        let cpi_ctx = CpiContext::new_with_signer(cpi_program, close_accounts, signer_seeds);
        close_account(cpi_ctx)?;

        
        Ok(())
    }
}

#[derive(Accounts)]
#[instruction(name: String)]
pub struct Initialize<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,

    #[account(
        init,
        payer = admin,
        space = 8 + Marketplace::INIT_SPACE,
        seeds = [b"marketplace", name.as_str().as_bytes()],
        bump
    )]
    pub marketplace: Account<'info, Marketplace>,

    #[account(
        seeds = [b"treasury", marketplace.key().as_ref()],
        bump
    )]
    pub treasury: SystemAccount<'info>,

    #[account(
        init,
        payer = admin,
        seeds = [b"rewards", marketplace.key().as_ref()],
        bump,
        mint::decimals = 6,
        mint::authority = marketplace,
    )]
    pub reward_mint: InterfaceAccount<'info, Mint>,

    pub system_program: Program<'info, System>,
    pub token_program: Interface<'info, TokenInterface>,
}

#[derive(Accounts)]
pub struct List<'info> {
    #[account(mut)]
    pub maker: Signer<'info>,

    #[account(
        seeds = [b"marketplace", marketplace.name.as_bytes()],
        bump = marketplace.bump
    )]
    pub marketplace: Account<'info, Marketplace>,

    /// The mint of the NFT being listed
    pub maker_mint: InterfaceAccount<'info, Mint>,

    #[account(
        mut,
        associated_token::mint = maker_mint,
        associated_token::authority = maker,
    )]
    pub maker_ata: InterfaceAccount<'info, TokenAccount>,

    /// vault ata for listing
    #[account(
        init,
        payer = maker,
        associated_token::mint = maker_mint,
        associated_token::authority = listing,
    )]
    pub vault: InterfaceAccount<'info, TokenAccount>,

    /// The verified collection mint for this listing
    pub collection_mint: InterfaceAccount<'info, Mint>,

    /// listing account pda storing listing data
    #[account(
        init,
        payer = maker,
        space = 8 + Listing::INIT_SPACE,
        seeds = [marketplace.key().as_ref(), maker_mint.key().as_ref()],
        bump
    )]
    pub listing: Account<'info, Listing>,

    /// Metadata account for the nft; must belong to collection_mint
    #[account(
        seeds = [
            b"metadata",
            metadata_program.key().as_ref(),
            maker_mint.key().as_ref()
        ],
        seeds::program = metadata_program.key(),
        bump,
        constraint = metadata.collection.as_ref().unwrap().key.as_ref() == collection_mint.key().as_ref(),
        constraint = metadata.collection.as_ref().unwrap().verified == true,
    )]
    pub metadata: Account<'info, MetadataAccount>,

    // Master edition for the nft
    #[account(
        seeds = [
            b"metadata",
            metadata_program.key().as_ref(),
            maker_mint.key().as_ref(),
            b"edition",
        ],
        seeds::program = metadata_program.key(),
        bump
    )]
    pub master_edition: Account<'info, MasterEditionAccount>,

    /// Metaplex token metadata program
    pub metadata_program: Program<'info, Metadata>,

    pub token_program: Interface<'info, TokenInterface>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,
}

/// First part of purchase: transfer SOL and NFT
#[derive(Accounts)]
pub struct PurchaseTransfer<'info> {
    #[account(mut)]
    pub taker: Signer<'info>,

    #[account(mut)]
    pub maker: SystemAccount<'info>,

    pub maker_mint: InterfaceAccount<'info, Mint>,

    #[account(
        mut,
        associated_token::mint = maker_mint,
        associated_token::authority = taker,
    )]
    pub taker_ata: InterfaceAccount<'info, TokenAccount>,
    
    #[account(
        mut,
        associated_token::mint = maker_mint,
        associated_token::authority = listing,
    )]
    pub vault: InterfaceAccount<'info, TokenAccount>,

    #[account(
        mut,
        seeds = [marketplace.key().as_ref(), maker_mint.key().as_ref()],
        bump = listing.bump
    )]
    pub listing: Account<'info, Listing>,

    #[account(
        mut,
        seeds = [b"treasury", marketplace.key().as_ref()],
        bump = marketplace.treasury_bump
    )]
    pub treasury: SystemAccount<'info>,

    #[account(
        seeds = [b"marketplace", marketplace.name.as_str().as_bytes()],
        bump = marketplace.bump
    )]
    pub marketplace: Account<'info, Marketplace>,

    pub token_program: Interface<'info, TokenInterface>,
    pub system_program: Program<'info, System>,
}

/// Second part of purchase: mint rewards and close listing
#[derive(Accounts)]
pub struct PurchaseRewards<'info> {
    #[account(mut)]
    pub taker: Signer<'info>,

    #[account(mut)]
    pub maker: SystemAccount<'info>,

    pub maker_mint: InterfaceAccount<'info, Mint>,

    #[account(
        mut,
        associated_token::mint = reward_mint,
        associated_token::authority = taker,
    )]
    pub taker_rewards_ata: InterfaceAccount<'info, TokenAccount>,
    
    #[account(
        mut,
        associated_token::mint = reward_mint,
        associated_token::authority = maker,
    )]
    pub maker_rewards_ata: InterfaceAccount<'info, TokenAccount>,

    #[account(
        mut,
        close = maker,
        seeds = [marketplace.key().as_ref(), maker_mint.key().as_ref()],
        bump = listing.bump
    )]
    pub listing: Account<'info, Listing>,

    #[account(
        mut,
        seeds = [b"marketplace", marketplace.name.as_str().as_bytes()],
        bump = marketplace.bump
    )]
    pub marketplace: Account<'info, Marketplace>,

    #[account(
        mut,
        seeds = [b"rewards", marketplace.key().as_ref()],
        bump = marketplace.rewards_bump,
        mint::decimals = 6,
        mint::authority = marketplace,
    )]
    pub reward_mint: InterfaceAccount<'info, Mint>,

    pub token_program: Interface<'info, TokenInterface>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct Delist<'info> {
    #[account(mut)]
    pub maker: Signer<'info>,

    #[account(
        seeds = [b"marketplace", marketplace.name.as_bytes()],
        bump = marketplace.bump
    )]
    pub marketplace: Account<'info, Marketplace>,

    /// The mint of the nft being listed
    pub maker_mint: InterfaceAccount<'info, Mint>,
    #[account(
        mut,
        associated_token::mint = maker_mint,
        associated_token::authority = maker,
    )]
    pub maker_ata: InterfaceAccount<'info, TokenAccount>,

    #[account(
        mut,
        associated_token::mint = maker_mint,
        associated_token::authority = listing,
    )]
    pub vault: InterfaceAccount<'info, TokenAccount>,

    pub collection_mint: InterfaceAccount<'info, Mint>,
    #[account(
        mut,
        close = maker,
        seeds = [marketplace.key().as_ref(), maker_mint.key().as_ref()],
        bump = listing.bump
    )]
    pub listing: Account<'info, Listing>,

    pub token_program: Interface<'info, TokenInterface>,
    pub system_program: Program<'info, System>,
    pub associated_token_program: Program<'info, AssociatedToken>,
}

#[account]
#[derive(InitSpace)]
pub struct Marketplace {
    pub admin: Pubkey,
    #[max_len(32)]
    pub name: String,
    pub fee: u16,
    pub treasury_bump: u8,
    pub rewards_bump: u8,
    pub bump: u8
}

#[account]
#[derive(InitSpace)]
pub struct Listing {
    pub maker: Pubkey,
    pub maker_mint: Pubkey,
    pub price: u64,
    pub bump: u8
}

#[error_code]
pub enum MarketplaceError {
    #[msg("Invalid Price")]
    InvalidPrice,
    #[msg("Invalid fee")]
    InvalidFee,
    #[msg("Invalid amount")]
    InvalidAmount,
    #[msg("Not an NFT (must have supply=1 and decimals=0)")]
    NotAnNft,
    #[msg("Seller does not own this nft")]
    NftNotOwned,
    #[msg("Invalid marketplace authority")]
    InvalidAuthority,
}