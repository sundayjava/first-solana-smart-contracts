// tests/payment-split.ts
// ^^^^^^^^^^^^^^^^^^^^^^^
// THIS IS THE FILE PATH

import * as anchor from "@coral-xyz/anchor";
import { Program } from "@coral-xyz/anchor";
import { PaymentSplit } from "../target/types/payment_split";
import { PublicKey, Keypair, SystemProgram, LAMPORTS_PER_SOL } from "@solana/web3.js";
import { expect } from "chai";

describe("payment-split", () => {
  // Configure the client
  const provider = anchor.AnchorProvider.env();
  anchor.setProvider(provider);

  const program = anchor.workspace.PaymentSplit as Program<PaymentSplit>;
  const authority = provider.wallet as anchor.Wallet;

  // Test recipients
  const recipient1 = Keypair.generate();
  const recipient2 = Keypair.generate();
  const recipient3 = Keypair.generate();

  let splitConfigPda: PublicKey;
  let bump: number;

  before(async () => {
    // Find PDA for split config
    [splitConfigPda, bump] = PublicKey.findProgramAddressSync(
      [Buffer.from("split-config"), authority.publicKey.toBuffer()],
      program.programId
    );

    console.log("Split Config PDA:", splitConfigPda.toBase58());
    console.log("Bump:", bump);
  });

  it("Initializes payment split", async () => {
    const recipients = [
      { address: recipient1.publicKey, shares: new anchor.BN(50) }, // 50%
      { address: recipient2.publicKey, shares: new anchor.BN(30) }, // 30%
      { address: recipient3.publicKey, shares: new anchor.BN(20) }, // 20%
    ];

    const tx = await program.methods
      .initialize(recipients, bump)
      .accounts({
        authority: authority.publicKey,
        splitConfig: splitConfigPda,
        systemProgram: SystemProgram.programId,
      })
      .rpc();

    console.log("Initialize tx:", tx);

    // Fetch and verify account
    const splitConfig = await program.account.splitConfig.fetch(splitConfigPda);
    
    expect(splitConfig.authority.toBase58()).to.equal(authority.publicKey.toBase58());
    expect(splitConfig.recipients.length).to.equal(3);
    expect(splitConfig.totalShares.toNumber()).to.equal(100);
  });

  it("Executes payment split", async () => {
    const amount = new anchor.BN(1 * LAMPORTS_PER_SOL); // 1 SOL

    // Get balances before
    const balance1Before = await provider.connection.getBalance(recipient1.publicKey);
    const balance2Before = await provider.connection.getBalance(recipient2.publicKey);
    const balance3Before = await provider.connection.getBalance(recipient3.publicKey);

    // Execute split
    const tx = await program.methods
      .executeSplit(amount)
      .accounts({
        sender: authority.publicKey,
        splitConfig: splitConfigPda,
        systemProgram: SystemProgram.programId,
      })
      .remainingAccounts([
        { pubkey: recipient1.publicKey, isSigner: false, isWritable: true },
        { pubkey: recipient2.publicKey, isSigner: false, isWritable: true },
        { pubkey: recipient3.publicKey, isSigner: false, isWritable: true },
      ])
      .rpc();

    console.log("Execute split tx:", tx);

    // Get balances after
    const balance1After = await provider.connection.getBalance(recipient1.publicKey);
    const balance2After = await provider.connection.getBalance(recipient2.publicKey);
    const balance3After = await provider.connection.getBalance(recipient3.publicKey);

    // Verify distributions (50%, 30%, 20%)
    const received1 = balance1After - balance1Before;
    const received2 = balance2After - balance2Before;
    const received3 = balance3After - balance3Before;

    console.log("Recipient 1 received:", received1 / LAMPORTS_PER_SOL, "SOL");
    console.log("Recipient 2 received:", received2 / LAMPORTS_PER_SOL, "SOL");
    console.log("Recipient 3 received:", received3 / LAMPORTS_PER_SOL, "SOL");

    expect(received1).to.be.approximately(0.5 * LAMPORTS_PER_SOL, 1);
    expect(received2).to.be.approximately(0.3 * LAMPORTS_PER_SOL, 1);
    expect(received3).to.be.approximately(0.2 * LAMPORTS_PER_SOL, 1);
  });

  it("Updates split configuration", async () => {
    const newRecipients = [
      { address: recipient1.publicKey, shares: new anchor.BN(60) },
      { address: recipient2.publicKey, shares: new anchor.BN(40) },
    ];

    const tx = await program.methods
      .updateSplit(newRecipients)
      .accounts({
        authority: authority.publicKey,
        splitConfig: splitConfigPda,
      })
      .rpc();

    console.log("Update split tx:", tx);

    // Verify update
    const splitConfig = await program.account.splitConfig.fetch(splitConfigPda);
    expect(splitConfig.recipients.length).to.equal(2);
    expect(splitConfig.totalShares.toNumber()).to.equal(100);
  });

  it("Closes split configuration", async () => {
    const balanceBefore = await provider.connection.getBalance(authority.publicKey);

    const tx = await program.methods
      .closeSplit()
      .accounts({
        authority: authority.publicKey,
        splitConfig: splitConfigPda,
      })
      .rpc();

    console.log("Close split tx:", tx);

    // Verify account is closed
    const accountInfo = await provider.connection.getAccountInfo(splitConfigPda);
    expect(accountInfo).to.be.null;

    // Verify rent was reclaimed
    const balanceAfter = await provider.connection.getBalance(authority.publicKey);
    expect(balanceAfter).to.be.greaterThan(balanceBefore);
  });

  it("Fails to initialize with no recipients", async () => {
    try {
      await program.methods
        .initialize([], bump)
        .accounts({
          authority: authority.publicKey,
          splitConfig: splitConfigPda,
          systemProgram: SystemProgram.programId,
        })
        .rpc();
      
      expect.fail("Should have thrown error");
    } catch (err: any) {
      expect(err.toString()).to.include("NoRecipients");
    }
  });
});