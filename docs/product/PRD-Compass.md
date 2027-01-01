# Compass · Know what is left after bills

[All five experiences](README.md) · [Current budget behavior](../looks.md) · [Privacy and recovery](../privacy.md)

**Success.** I can tell what remains in this month’s plan, which bills I have already allowed for and what changed since yesterday. When a payment arrives, the number still makes sense. I can trace every cent and correct a mistake myself.

## The person and the problem

Someone deciding whether to spend $25 sees $42.25 left in a budget. A $20 bill is still coming. They need to see both facts before deciding. Another person may already have a spreadsheet and need to understand one confusing charge. Neither should have to connect a bank, categorize a year of history or disclose a balance to begin.

**Today.** Home shows one repeating monthly USD limit, recorded spending, money left and categories with transactions. Connected spreadsheets have separate behavior. The gap is telling which of the remaining dollars are already spoken for and explaining how a payment changes the plan.

## First usable version

### First 30 seconds

**Track spending** opens directly to an amount field. The first screen contains one question, the amount, today’s date and the save action. The local USD workspace supplies the currency. No monthly plan, account connection, category list or sample figures intervene.

| Moment | What the person sees | What they can do |
| --- | --- | --- |
| Arrive | **How much did you spend?** followed by an empty dollar field and **Today** | Type 12.50 on the numeric keypad. Change the date if needed. |
| Before saving | **Save $12.50 expense** above the keyboard | Confirm the amount. Blank, zero or incomplete input keeps Save unavailable with a short explanation. |
| After saving | **$12.50 recorded in April** with “1 expense” and a row reading “Today · $12.50” | Tap the row to edit, choose **Undo** or **Add another**. A category and a description can wait. |

The amount typed becomes the first line in the month’s history. Dismiss the keyboard and show the result in place. Announce “Expense saved. One expense recorded in April, $12.50.” Avoid a success screen that hides the record. Keep cents visible. On a failed write keep the amount in the field and offer **Retry**. A repeated tap cannot create another expense. Undo of the only entry restores the empty screen.

### Make the second purchase useful

Add $7.50 for the bus. Home reads **$20.00 recorded in April · 2 expenses**. Tap either amount to inspect it. Correct lunch to $10 and the total becomes $17.50. The person can keep using Compass this way indefinitely. An optional **Set monthly limit** belongs below the history. Never prompt for income or assume spending before the first entry was zero.

Someone who has bought nothing yet can choose **What would be left?** under the first field. Reuse the purchase comparison with two inputs, “Amount you set aside” and “Price.” With $40 and $12.50, show “You’d have $27.50 left from that $40.” This is a one-time calculation. Closing it leaves the ledger and monthly limit untouched. No invented balance and no fake purchase to clean up.

### Introduce planning when requested

After **Set monthly limit**, ask “How much do you want to spend this month?” Preview the result using entries already made this month and explain that earlier purchases may be missing. Never treat an unknown limit as zero. A deliberate zero is valid.

With a limit, lead with **Left in your plan**. Once a bill is reserved, lead with **Left after bills** and show how the amount was calculated. Show the month, scope and last update on the same screen. Use **Record expense** as the everyday action. **Reserve a bill** sits beside the calculation. Balances, holdings and account setup stay out of the way.

A sample Home after entering two expenses and a bill would read as follows.

> **April · $22.25 left after bills**\
> $120.00 monthly limit − $77.75 spent = $42.25 left\
> $20.00 reserved for Internet on April 18\
> Based on your entries through April 12. Your bank balance may differ.

Each amount opens its contributing records. The month control changes the period everywhere. Back returns to the same month, category and row. A negative result reads “$7.75 over plan.” Never clamp it to zero or depend on red.

### Follow the money once

1. **Set monthly limit.** Enter $120. Preview “April and future months.” Save. Future changes start in the selected month and leave earlier months alone. There is no automatic carryover.
2. **Record expense.** Focus the numeric keypad. Enter $42.75, choose Groceries and save. Store the amount, date and category. Merchant and memo are optional. Default date is today, shown before save. Enter $35 for Transport. The spent total opens both rows.
3. **Reserve a bill.** Enter Internet, $20 and April 18. Offer **Once** or **Monthly**, default Once. Show the next occurrence before repeating. A reservation can be edited or released without writing a transaction. It never initiates a payment.
4. **Check a choice.** Tap the amount to see the calculation. Optionally enter a hypothetical $25. Show “That would put you $2.75 over this plan.” Closing the comparison leaves no transaction, reservation or change to the limit.
5. **Record the payment.** From the bill choose **Record payment** or **Match existing expense**. Preview the transaction, the reservation it will replace and the resulting amounts. Confirm once. Keep the paid bill and linked expense available for inspection.
6. **Correct it.** Undo a new payment to remove that entry and reopen its reservation. Undo a match to an existing expense to keep that expense and reopen the reservation. Say which will happen before undo. Never delete an imported expense just to unmatch it.

**Delight.** On confirmation the $20 moves from Reserved to Spent while $22.25 stays in place. A short explanation says “Internet paid. You already set this money aside.” With reduced motion the two rows update together. A screen reader announces the unchanged amount once. This is the moment to earn trust.

### Make every number reproducible

Use integer USD cents. Accept up to two fractional digits. Ask for correction if precision or currency is unsupported. Use the transaction’s posted date and the bill occurrence’s due date in the displayed month. A pending charge can be reviewed separately. It never silently enters posted spending.

- **Spent** equals posted expenses less posted refunds. Exclude transfers, income, pending transactions and confirmed duplicates. An uncategorized expense still counts. A refund belongs to its posted month. If refunds exceed expenses, label the net credit explicitly.
- **Left** equals the period’s limit less spent.
- **Reserved** equals the sum of open amounts on confirmed bills due that month. A date passing cannot mark a bill paid. A partial payment reduces its reservation by the linked amount. A confirmed final payment releases any remainder.
- **Uncommitted** equals left less reserved. Show the result with the current scope, including missing sources. Never represent it as cash available in an account.

| April snapshot | Spent | Left | Reserved | Uncommitted |
| --- | ---: | ---: | ---: | ---: |
| Groceries and Transport | $77.75 | $42.25 | $0.00 | $42.25 |
| Reserve Internet | $77.75 | $42.25 | $20.00 | $22.25 |
| Record $8 partial payment | $85.75 | $34.25 | $12.00 | $22.25 |
| Record remaining $12 | $97.75 | $22.25 | $0.00 | $22.25 |
| Receive $5 grocery refund | $92.75 | $27.25 | $0.00 | $27.25 |

### What could make that number wrong?

| Situation | Required result |
| --- | --- |
| Actual bill is $23 | Preview a $3 increase. Confirming the full payment against the original $20 reserve leaves $19.25 uncommitted in the original example. |
| A $20 payment arrives through import | Offer the existing reservation as a candidate. Show both dates and the possible overlap. While unresolved, label the estimate and show the impact of matching. Confirming links one expense. |
| Same transaction is imported again | Same source and transaction ID updates once. A similar amount and date alone require review. Two real $20 purchases must remain possible. |
| A bill is paid across months | Count the expense in its posted month. Release the linked occurrence in its due month. Preview both month totals. Keep unresolved earlier bills visible separately. Never silently roll them forward. |
| A monthly bill falls on the 31st | Use the last day in a shorter month and return to the 31st when available. Editing offers **This bill** or **This and future bills**. Preserve matched history. |
| A source is stale or inaccessible | Show which period or account is missing. Label the calculation as partial or hide it when the inputs cannot be verified. Keep manual records and retry available. Missing data is never $0. |

## Depth after the first version

- **Recurring costs.** Present likely recurring charges for review with their dates and past amounts. A person chooses whether to reserve them. Dismissing a suggestion leaves the ledger alone. Provide a calendar of upcoming charges without exporting merchant details.
- **Categories.** Let a person split an expense. Require splits to total the original cents. A category plan allocates part of the single limit. Never subtract category limits again. Show the transactions explaining a change since the last visit.
- **Household decisions.** Start with personal records. Only after separate identity and revocation are available, allow deliberate sharing of a specific plan with a preview of exactly which totals or rows others receive. No access to an entire account by association.

## What to study and offer

Use Monarch for seeing a plan in context and Rocket Money for identifying commitments. Use Copilot Money for tracing a change and [Dime](https://apps.apple.com/us/app/dime-budget-expense-tracker/id1635280255) for fast entry. YNAB and [Today’s Budget](https://apps.apple.com/us/app/todays-budget-saving-is-fun/id1593868439) inform setting money aside and testing a decision.

Offer **Statement import**, **Spreadsheet connection**, **Recurring charge review** and **Category plans**. Label source and coverage. Keep local and connected views distinct until the person confirms overlap. No bank credentials required, automatic transfers, subscription cancellation, investment recommendations or currency conversion in this scope.

## Acceptance and measurement

- **Cold start.** Follow the [first-use test](README.md#the-first-30-seconds) with $12.50 and no prior records. Restart and find one expense, no limit and no invented balance. Repeat with the two purchases and correction above. Independently check that the $40 comparison saves nothing.

- **Pilot target.** From the April screen explain the two remaining amounts within 20 seconds and identify the bill. Match its $20 payment and locate the underlying expense unaided. Count a correct explanation separately from a completed match.
- **Arithmetic test.** Reproduce every table row exactly. A transfer changes none of the totals. Repeat a payment confirmation, undo it and reopen. Verify both bill and ledger. A failed save cannot leave one updated without the other.
- **Privacy test.** Lock or leave the financial view. Ensure private amounts and merchants never appear in general suggestions, shared calendars or a limited phone session. Export only after showing period, accounts and included fields.
- **Surface equivalence.** On CLI and in the apps, list a month, inspect the formula, preview a payment, confirm by ID, undo and inspect again. Large type stacks amounts with labels. A screen reader speaks dollars, cents and negative amounts in order.
