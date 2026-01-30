import * as anchor from "@coral-xyz/anchor";
import { Program } from "@coral-xyz/anchor";
import { Practice } from "../target/types/practice";
import { 
  Keypair, 
  LAMPORTS_PER_SOL, 
  PublicKey, 
  SystemProgram,
  ComputeBudgetProgram,
} from "@solana/web3.js";
import {
  TOKEN_PROGRAM_ID,
  ASSOCIATED_TOKEN_PROGRAM_ID,
  getAssociatedTokenAddressSync,
  getAccount,
  createAssociatedTokenAccountInstruction,
} from "@solana/spl-token";
import { 
  Metaplex,
  keypairIdentity,
} from "@metaplex-foundation/js";

const TOKEN_METADATA_PROGRAM_ID = new PublicKey('metaqbxxUerdq28cj1RbAWkYQm3ybzjb6a8bt518x1s');

describe("NFT Marketplace", () => {
  const provider = anchor.AnchorProvider.env();
  anchor.setProvider(provider);

  const program = anchor.workspace.Practice as Program<Practice>;
  const connection = provider.connection;

  // Test accounts
  const admin = Keypair.generate();
  const maker = Keypair.generate();
  const taker = Keypair.generate();

  // Marketplace configuration
  const marketplaceName = "TestMarket";
  const marketplaceFee = 250; // 2.5%

  // PDAs
  let marketplacePda: PublicKey;
  let treasuryPda: PublicKey;
  let rewardMintPda: PublicKey;
  let listingPda: PublicKey;

  // NFT accounts
  let collectionMint: PublicKey;
  let collectionMetadataAccount: PublicKey;
  let collectionMasterEdition: PublicKey;
  let nftMint: PublicKey;
  let makerNftAta: PublicKey;
  let takerNftAta: PublicKey;
  let vaultAta: PublicKey;
  let metadataAccount: PublicKey;
  let masterEditionAccount: PublicKey;

  // Reward token accounts
  let makerRewardsAta: PublicKey;
  let takerRewardsAta: PublicKey;

  const nftPrice = new anchor.BN(1 * LAMPORTS_PER_SOL);

  // Metaplex instances
  let metaplexAdmin: Metaplex;
  let metaplexMaker: Metaplex;

  beforeAll(async () => {
    // Airdrop SOL to test accounts
    const airdropAmount = 10 * LAMPORTS_PER_SOL;
    
    await connection.confirmTransaction(
      await connection.requestAirdrop(admin.publicKey, airdropAmount)
    );
    await connection.confirmTransaction(
      await connection.requestAirdrop(maker.publicKey, airdropAmount)
    );
    await connection.confirmTransaction(
      await connection.requestAirdrop(taker.publicKey, airdropAmount)
    );

    // Initialize Metaplex instances
    metaplexAdmin = Metaplex.make(connection)
      .use(keypairIdentity(admin));

    metaplexMaker = Metaplex.make(connection)
      .use(keypairIdentity(maker));

    console.log("Admin:", admin.publicKey.toBase58());
    console.log("Maker:", maker.publicKey.toBase58());
    console.log("Taker:", taker.publicKey.toBase58());
  });

  describe("Initialize Marketplace", () => {
    it("Initializes the marketplace successfully", async () => {
      [marketplacePda] = PublicKey.findProgramAddressSync(
        [Buffer.from("marketplace"), Buffer.from(marketplaceName)],
        program.programId
      );

      [treasuryPda] = PublicKey.findProgramAddressSync(
        [Buffer.from("treasury"), marketplacePda.toBuffer()],
        program.programId
      );

      [rewardMintPda] = PublicKey.findProgramAddressSync(
        [Buffer.from("rewards"), marketplacePda.toBuffer()],
        program.programId
      );

      const tx = await program.methods
        .initialize(marketplaceName, marketplaceFee)
        .accountsStrict({
          admin: admin.publicKey,
          marketplace: marketplacePda,
          treasury: treasuryPda,
          rewardMint: rewardMintPda,
          systemProgram: SystemProgram.programId,
          tokenProgram: TOKEN_PROGRAM_ID,
        })
        .signers([admin])
        .rpc();

      console.log("Initialize transaction:", tx);

      const marketplaceAccount = await program.account.marketplace.fetch(marketplacePda);
      expect(marketplaceAccount.admin.toBase58()).toEqual(admin.publicKey.toBase58());
      expect(marketplaceAccount.name).toEqual(marketplaceName);
      expect(marketplaceAccount.fee).toEqual(marketplaceFee);

      console.log("✓ Marketplace initialized");
    });
  });

  describe("Create NFT Collection and Mint", () => {
    it("Creates a collection mint and NFT", async () => {
      // Create Collection using Metaplex JS SDK
      const { nft: collection } = await metaplexAdmin.nfts().create({
        uri: "https://example.com/collection.json",
        name: "Test Collection",
        symbol: "TCOL",
        sellerFeeBasisPoints: 0,
        isCollection: true,
      });

      collectionMint = collection.address;
      collectionMetadataAccount = collection.metadataAddress;
      collectionMasterEdition = collection.edition.address;

      console.log("Collection Mint:", collectionMint.toBase58());
      console.log("✓ Collection created");

      // Create NFT using Metaplex JS SDK
      const { nft } = await metaplexMaker.nfts().create({
        uri: "https://example.com/nft.json",
        name: "Test NFT",
        symbol: "TNFT",
        sellerFeeBasisPoints: 0,
        collection: collectionMint,
      });

      nftMint = nft.address;
      metadataAccount = nft.metadataAddress;
      masterEditionAccount = nft.edition.address;

      console.log("NFT Mint:", nftMint.toBase58());
      console.log("✓ NFT created");

      // Verify collection
      await metaplexAdmin.nfts().verifyCollection({
        mintAddress: nftMint,
        collectionMintAddress: collectionMint,
      });

      console.log("✓ NFT collection verified");

      // Get maker's ATA
      makerNftAta = getAssociatedTokenAddressSync(
        nftMint,
        maker.publicKey
      );
    });
  });

  describe("List NFT", () => {
    it("Lists an NFT on the marketplace", async () => {
      [listingPda] = PublicKey.findProgramAddressSync(
        [marketplacePda.toBuffer(), nftMint.toBuffer()],
        program.programId
      );

      vaultAta = getAssociatedTokenAddressSync(
        nftMint,
        listingPda,
        true
      );

      const tx = await program.methods
        .list(nftPrice)
        .accountsStrict({
          maker: maker.publicKey,
          marketplace: marketplacePda,
          makerMint: nftMint,
          makerAta: makerNftAta,
          vault: vaultAta,
          collectionMint: collectionMint,
          listing: listingPda,
          metadata: metadataAccount,
          masterEdition: masterEditionAccount,
          metadataProgram: TOKEN_METADATA_PROGRAM_ID,
          tokenProgram: TOKEN_PROGRAM_ID,
          associatedTokenProgram: ASSOCIATED_TOKEN_PROGRAM_ID,
          systemProgram: SystemProgram.programId,
        })
        .signers([maker])
        .rpc();

      console.log("List transaction:", tx);

      const listingAccount = await program.account.listing.fetch(listingPda);
      expect(listingAccount.maker.toBase58()).toEqual(maker.publicKey.toBase58());
      expect(listingAccount.makerMint.toBase58()).toEqual(nftMint.toBase58());
      expect(listingAccount.price.toString()).toEqual(nftPrice.toString());

      const vaultAccount = await getAccount(connection, vaultAta);
      expect(vaultAccount.amount.toString()).toEqual("1");

      console.log("✓ NFT listed successfully");
    });
  });

  describe("Purchase NFT", () => {
    it("Purchases an NFT from the marketplace (split into 2 transactions)", async () => {
      takerNftAta = getAssociatedTokenAddressSync(
        nftMint,
        taker.publicKey
      );

      makerRewardsAta = getAssociatedTokenAddressSync(
        rewardMintPda,
        maker.publicKey
      );

      takerRewardsAta = getAssociatedTokenAddressSync(
        rewardMintPda,
        taker.publicKey
      );

      // Create NFT ATA for taker (to receive the NFT)
      const createTakerNftAtaIx = createAssociatedTokenAccountInstruction(
        taker.publicKey, // payer
        takerNftAta,
        taker.publicKey, // owner
        nftMint
      );

      // Create reward token ATAs for maker and taker
      const createMakerRewardsAtaIx = createAssociatedTokenAccountInstruction(
        taker.publicKey, // payer
        makerRewardsAta,
        maker.publicKey, // owner
        rewardMintPda
      );

      const createTakerRewardsAtaIx = createAssociatedTokenAccountInstruction(
        taker.publicKey, // payer
        takerRewardsAta,
        taker.publicKey, // owner
        rewardMintPda
      );

      const makerBalanceBefore = await connection.getBalance(maker.publicKey);
      const treasuryBalanceBefore = await connection.getBalance(treasuryPda);

      try {
        // FIRST TRANSACTION: Transfer SOL and NFT
        const tx1 = await program.methods
          .purchaseTransfer()
          .accountsStrict({
            taker: taker.publicKey,
            maker: maker.publicKey,
            makerMint: nftMint,
            takerAta: takerNftAta,
            vault: vaultAta,
            listing: listingPda,
            treasury: treasuryPda,
            marketplace: marketplacePda,
            tokenProgram: TOKEN_PROGRAM_ID,
            systemProgram: SystemProgram.programId,
          })
          .preInstructions([createTakerNftAtaIx])
          .signers([taker])
          .rpc();

        console.log("Purchase Transfer transaction:", tx1);

        // Verify NFT was transferred
        const takerNftAccount = await getAccount(connection, takerNftAta);
        expect(takerNftAccount.amount.toString()).toEqual("1");

        // SECOND TRANSACTION: Mint rewards and close listing
        const tx2 = await program.methods
          .purchaseRewards()
          .accountsStrict({
            taker: taker.publicKey,
            maker: maker.publicKey,
            makerMint: nftMint,
            takerRewardsAta: takerRewardsAta,
            makerRewardsAta: makerRewardsAta,
            listing: listingPda,
            marketplace: marketplacePda,
            rewardMint: rewardMintPda,
            tokenProgram: TOKEN_PROGRAM_ID,
            systemProgram: SystemProgram.programId,
          })
          .preInstructions([createMakerRewardsAtaIx, createTakerRewardsAtaIx])
          .signers([taker])
          .rpc();

        console.log("Purchase Rewards transaction:", tx2);
      } catch (error) {
        console.error("Purchase error:", error);
        throw error;
      }

      const makerBalanceAfter = await connection.getBalance(maker.publicKey);
      const treasuryBalanceAfter = await connection.getBalance(treasuryPda);

      const expectedFee = nftPrice.toNumber() * marketplaceFee / 10000;
      const expectedMakerReceived = nftPrice.toNumber() - expectedFee;

      // Check balances are approximately correct (allow for transaction fees and rent refunds)
      // Maker receives: sale price - fee + rent refund from vault closure (~2-3 SOL)
      const makerActualReceived = makerBalanceAfter - makerBalanceBefore;
      expect(makerActualReceived).toBeGreaterThan(expectedMakerReceived - 1000000);
      expect(makerActualReceived).toBeLessThan(expectedMakerReceived + 5000000); // Allow for vault rent refund

      expect(treasuryBalanceAfter - treasuryBalanceBefore).toBeGreaterThan(expectedFee - 1000);
      expect(treasuryBalanceAfter - treasuryBalanceBefore).toBeLessThan(expectedFee + 1000);

      const makerRewardsAccount = await getAccount(connection, makerRewardsAta);
      const takerRewardsAccount = await getAccount(connection, takerRewardsAta);

      expect(makerRewardsAccount.amount.toString()).toEqual(nftPrice.toString());
      expect(takerRewardsAccount.amount.toString()).toEqual(nftPrice.toString());

      // Check that listing is closed
      await expect(program.account.listing.fetch(listingPda)).rejects.toThrow();

      console.log("✓ NFT purchased successfully");
    });
  });

  describe("Delist NFT", () => {
    let secondNftMint: PublicKey;
    let secondMakerAta: PublicKey;
    let secondVaultAta: PublicKey;
    let secondListingPda: PublicKey;
    let secondMetadataAccount: PublicKey;
    let secondMasterEditionAccount: PublicKey;

    it("Creates and lists a second NFT", async () => {
      // Create second NFT
      const { nft } = await metaplexMaker.nfts().create({
        uri: "https://example.com/nft2.json",
        name: "Test NFT 2",
        symbol: "TNFT2",
        sellerFeeBasisPoints: 0,
        collection: collectionMint,
      });

      secondNftMint = nft.address;
      secondMetadataAccount = nft.metadataAddress;
      secondMasterEditionAccount = nft.edition.address;

      // Verify collection
      await metaplexAdmin.nfts().verifyCollection({
        mintAddress: secondNftMint,
        collectionMintAddress: collectionMint,
      });

      secondMakerAta = getAssociatedTokenAddressSync(
        secondNftMint,
        maker.publicKey
      );

      [secondListingPda] = PublicKey.findProgramAddressSync(
        [marketplacePda.toBuffer(), secondNftMint.toBuffer()],
        program.programId
      );

      secondVaultAta = getAssociatedTokenAddressSync(
        secondNftMint,
        secondListingPda,
        true
      );

      await program.methods
        .list(nftPrice)
        .accountsStrict({
          maker: maker.publicKey,
          marketplace: marketplacePda,
          makerMint: secondNftMint,
          makerAta: secondMakerAta,
          vault: secondVaultAta,
          collectionMint: collectionMint,
          listing: secondListingPda,
          metadata: secondMetadataAccount,
          masterEdition: secondMasterEditionAccount,
          metadataProgram: TOKEN_METADATA_PROGRAM_ID,
          tokenProgram: TOKEN_PROGRAM_ID,
          associatedTokenProgram: ASSOCIATED_TOKEN_PROGRAM_ID,
          systemProgram: SystemProgram.programId,
        })
        .signers([maker])
        .rpc();

      console.log("✓ Second NFT listed");
    });

    it("Delists an NFT from the marketplace", async () => {
      // After listing, the vault should have the NFT, not the maker
      const vaultBefore = await getAccount(connection, secondVaultAta);
      expect(vaultBefore.amount.toString()).toEqual("1");

      const tx = await program.methods
        .delist()
        .accountsStrict({
          maker: maker.publicKey,
          marketplace: marketplacePda,
          makerMint: secondNftMint,
          makerAta: secondMakerAta,
          vault: secondVaultAta,
          collectionMint: collectionMint,
          listing: secondListingPda,
          tokenProgram: TOKEN_PROGRAM_ID,
          systemProgram: SystemProgram.programId,
          associatedTokenProgram: ASSOCIATED_TOKEN_PROGRAM_ID,
        })
        .signers([maker])
        .rpc();

      console.log("Delist transaction:", tx);

      const makerAtaAfter = await getAccount(connection, secondMakerAta);
      expect(makerAtaAfter.amount.toString()).toEqual("1");

      // Check that listing is closed
      await expect(program.account.listing.fetch(secondListingPda)).rejects.toThrow();

      // Check that vault is closed
      await expect(getAccount(connection, secondVaultAta)).rejects.toThrow();

      console.log("✓ NFT delisted successfully");
    });
  });
});