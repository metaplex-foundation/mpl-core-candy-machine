//! Minimal client for the Civic Gateway program.
//!
//! The `solana-gateway` crate is pinned to Solana 1.18, so the account layout and
//! the one instruction used by the `Gatekeeper` guard are defined here. The account
//! type only derives `BorshDeserialize` to keep it out of the program's IDL.

use anchor_lang::prelude::{borsh::BorshDeserialize, *};
use solana_program::instruction::{AccountMeta, Instruction};

pub const GATEWAY_PROGRAM_ID: Pubkey =
    solana_program::pubkey!("gatem74V238djXdzWnJf94Wo1DcnuGkfijbf3AuBhfs");

const NETWORK_EXPIRE_FEATURE_SEED: &[u8] = b"expire";

/// Index of `ExpireToken` in the gateway program's instruction enum.
const EXPIRE_TOKEN_DISCRIMINATOR: u8 = 7;

/// State of a gateway token that is neither frozen (1) nor revoked (2).
const GATEWAY_TOKEN_ACTIVE: u8 = 0;

/// Account layout of a gateway token.
#[derive(BorshDeserialize, Clone, Debug)]
#[borsh(crate = "anchor_lang::prelude::borsh")]
pub struct GatewayToken {
    pub version: u8,
    pub parent_gateway_token: Option<Pubkey>,
    pub owner_wallet: Pubkey,
    pub owner_identity: Option<Pubkey>,
    pub gatekeeper_network: Pubkey,
    pub issuing_gatekeeper: Pubkey,
    pub state: u8,
    pub expire_time: Option<i64>,
}

impl GatewayToken {
    /// Whether the token was issued to `owner` by `network`, is active and has not
    /// expired at `now`.
    pub fn is_valid(&self, owner: &Pubkey, network: &Pubkey, now: i64) -> bool {
        self.owner_wallet == *owner
            && self.gatekeeper_network == *network
            && self.state == GATEWAY_TOKEN_ACTIVE
            && self
                .expire_time
                .is_none_or(|expire_time| now <= expire_time)
    }
}

/// Returns whether the account is a valid gateway token for the owner and network.
pub fn verify_gateway_token(
    gateway_token_info: &AccountInfo,
    owner: &Pubkey,
    network: &Pubkey,
) -> Result<bool> {
    if gateway_token_info.owner != &GATEWAY_PROGRAM_ID {
        return Ok(false);
    }

    // the account can be larger than the token, so trailing bytes are allowed
    let data = gateway_token_info.try_borrow_data()?;
    match GatewayToken::deserialize(&mut &data[..]) {
        Ok(token) => Ok(token.is_valid(owner, network, Clock::get()?.unix_timestamp)),
        Err(_) => Ok(false),
    }
}

/// Derives the address of the network's expire feature account.
pub fn find_expire_address(network: &Pubkey) -> Pubkey {
    Pubkey::find_program_address(
        &[network.as_ref(), NETWORK_EXPIRE_FEATURE_SEED],
        &GATEWAY_PROGRAM_ID,
    )
    .0
}

/// Creates the instruction that expires a gateway token.
pub fn expire_token(
    gateway_token: Pubkey,
    owner: Pubkey,
    network: &Pubkey,
    expire_address: Pubkey,
) -> Instruction {
    // discriminator, empty optional padding, gatekeeper network
    let mut data = vec![EXPIRE_TOKEN_DISCRIMINATOR, 0];
    data.extend_from_slice(network.as_ref());

    Instruction {
        program_id: GATEWAY_PROGRAM_ID,
        accounts: vec![
            AccountMeta::new(gateway_token, false),
            AccountMeta::new_readonly(owner, true),
            AccountMeta::new_readonly(expire_address, false),
        ],
        data,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token(state: u8, expire_time: Option<i64>) -> GatewayToken {
        GatewayToken {
            version: 0,
            parent_gateway_token: None,
            owner_wallet: Pubkey::new_from_array([1; 32]),
            owner_identity: None,
            gatekeeper_network: Pubkey::new_from_array([2; 32]),
            issuing_gatekeeper: Pubkey::new_from_array([3; 32]),
            state,
            expire_time,
        }
    }

    #[test]
    fn validates_owner_network_state_and_expiry() {
        let (owner, network) = (
            Pubkey::new_from_array([1; 32]),
            Pubkey::new_from_array([2; 32]),
        );
        let active = token(GATEWAY_TOKEN_ACTIVE, Some(100));

        assert!(active.is_valid(&owner, &network, 100));
        assert!(!active.is_valid(&owner, &network, 101));
        assert!(!active.is_valid(&network, &network, 100));
        assert!(!active.is_valid(&owner, &owner, 100));
        assert!(token(GATEWAY_TOKEN_ACTIVE, None).is_valid(&owner, &network, i64::MAX));
        assert!(!token(1, None).is_valid(&owner, &network, 0));
        assert!(!token(2, None).is_valid(&owner, &network, 0));
    }

    #[test]
    fn derives_the_expire_address_of_known_networks() {
        // the pairs that the `solana-gateway` crate hard-codes
        for (network, expire_address) in [
            (
                "ignREusXmGrscGNUesoU9mxfds9AiYTezUKex2PsZV6",
                "DH46SxsYWBMf3Ca1hPMUYyZzQpf9bfAw93ncUKhvZCWA",
            ),
            (
                "tibePmPaoTgrs929rWpu755EXaxC7M3SthVCf6GzjZt",
                "BNkYz4VZFuNaLey1hF1GCjFfN1p11trYouGPKqwH7ioJ",
            ),
            (
                "ttib7tuX8PTWPqFsmUFQTj78MbRhUmqxidJRDv4hRRE",
                "GbFW949aZ2nRWMxEvd2AX7RQ47Q2GK1CDuN4F6TQFWgt",
            ),
        ] {
            assert_eq!(
                find_expire_address(&network.parse().unwrap()).to_string(),
                expire_address
            );
        }
    }
}
