use super::*;
use sakina_finance::{Bill, Transaction};
#[derive(Default)]
pub(super) struct Draft {
    pub(super) reserving: bool,
    name: TextEdit,
    amount: TextEdit,
    day: Option<TextEdit>,
    pub(super) undo: Option<(usize, Transaction, Option<Bill>)>,
}

fn reserve(s: &mut State, tx: &mut Tx) -> Outcome {
    let plan = &s.finance_view.plan;
    let name = plan.name.text.trim().to_owned();
    if name.is_empty() || name.chars().count() > 80 || name.chars().any(char::is_control) {
        return Err("Enter a bill name up to 80 characters.".into());
    }
    let amount = Money::parse(plan.amount.text.trim())?;
    if amount <= Money::ZERO {
        return Err("Enter a positive bill amount.".into());
    }
    let bill = Bill {
        month: s.display(s.now, "%Y-%m"),
        name,
        amount,
    };
    s.update(|d, _| {
        if d.finance.bills.contains(&bill) {
            return Err("This bill is already reserved.".into());
        }
        d.finance.bills.push(bill);
        Ok(())
    })?;
    s.finance_view.plan = Draft::default();
    tx.blur();
    s.notice = "Reserved for this month. No expense recorded.".into();
    Ok(())
}

pub(super) fn bills(s: &State, t: Theme, month: &str) -> El {
    let p = &s.finance_view.plan;
    if p.reserving {
        return col()
            .key("bill-form")
            .w_full()
            .gap(8.)
            .child(t.heading("Reserve for this month"))
            .child(t.small("Only include bills you haven’t recorded as expenses."))
            .child(
                t.field(&p.name, "bill-name", "Bill name")
                    .on_edit(|s: &mut State| &mut s.finance_view.plan.name),
            )
            .child(
                t.field(&p.amount, "bill-amount", "Amount in USD")
                    .on_edit(|s: &mut State| &mut s.finance_view.plan.amount),
            )
            .child(
                row()
                    .flex_wrap()
                    .gap(8.)
                    .child(t.primary("reserve", "Reserve", reserve))
                    .child(
                        t.button("cancel-bill", "Cancel", |s| {
                            s.finance_view.plan.reserving = false;
                            Ok(())
                        })
                        .fill(t.card),
                    ),
            );
    }
    let mut list = col().key("bill-list").w_full().gap(6.);
    for (i, bill) in s
        .data
        .finance
        .bills
        .iter()
        .enumerate()
        .filter(|(_, b)| b.month == month)
    {
        let pay = bill.clone();
        let release = bill.clone();
        list = list
            .child(
                t.body(format!("{} · {} reserved", bill.name, bill.amount))
                    .wrap_anywhere(),
            )
            .child(
                row()
                    .w_full()
                    .gap(6.)
                    .flex_wrap()
                    .child(
                        t.action(format!("pay-{i}"), "Record payment", move |s, tx| {
                            record(s, tx, Some((i, pay.clone())))
                        }),
                    )
                    .child(
                        t.button(
                            format!("release-{i}"),
                            "Already recorded · release",
                            move |s| {
                                s.update(|d, _| {
                                    if d.finance.bills.get(i) != Some(&release) {
                                        return Err("Review the updated bills.".into());
                                    }
                                    d.finance.bills.remove(i);
                                    Ok(())
                                })?;
                                s.finance_view.released = vec![release.clone()];
                                s.notice = "Reservation released. Expenses unchanged.".into();
                                Ok(())
                            },
                        )
                        .fill(t.card)
                        .help("Remove just the reservation, for example if payment was imported"),
                    ),
            );
    }
    list.child(row().child(t.action("add-bill", "Reserve a bill", |s, tx| {
        tx.instant();
        s.finance_view.plan.reserving = true;
        tx.focus("bill-name", true);
        Ok(())
    })))
}

fn record(s: &mut State, tx: &mut Tx, bill: Option<(usize, Bill)>) -> Outcome {
    let today = s.day();
    let view = &s.finance_view;
    let mut day = today.clone();
    let (category, amount) = if let Some((_, b)) = &bill {
        if !today.starts_with(&b.month) {
            return Err("Review this month’s bills.".into());
        }
        (b.name.clone(), b.amount.decimal())
    } else {
        if let Some(input) = &view.plan.day {
            let date: chrono::NaiveDate = input
                .text
                .trim()
                .parse()
                .map_err(|_| "Enter a date as YYYY-MM-DD.")?;
            day = date.to_string();
            if day > today || !day.starts_with(&today[..7]) {
                return Err("Choose today or an earlier day this month.".into());
            }
        }
        let category = view.category_input.text.trim();
        (
            if category.is_empty() {
                "Uncategorized".to_owned()
            } else {
                category.into()
            },
            view.amount_input.text.clone(),
        )
    };
    let i = s.data.finance.transactions.len();
    s.update(|d, _| {
        if let Some((index, b)) = &bill {
            if d.finance.bills.get(*index) != Some(b) {
                return Err("Review the updated bills.".into());
            }
            d.finance.bills.remove(*index);
        }
        d.finance.record_expense(&day, &category, &amount)
    })?;
    let saved = s.data.finance.transactions[i].clone();
    let payment = bill.is_some();
    if !payment {
        s.finance_view.amount_input = TextEdit::default();
        s.finance_view.category_input = TextEdit::default();
        s.finance_view.plan.day = None;
    }
    s.finance_view.released.clear();
    s.finance_view.plan.undo = Some((i, saved, bill.map(|(_, b)| b)));
    tx.blur();
    s.notice = if payment {
        "Payment recorded. You already set this money aside."
    } else {
        "Expense recorded."
    }
    .into();
    Ok(())
}

fn undo(s: &mut State) -> Outcome {
    let (i, expected, bill) = s.finance_view.plan.undo.clone().ok_or("Nothing to undo.")?;
    s.update(|d, _| {
        if d.finance.transactions.len() != i + 1 || d.finance.transactions.get(i) != Some(&expected)
        {
            return Err("Expenses changed. Review the ledger.".into());
        }
        if let Some(b) = bill {
            if d.finance.bills.contains(&b) {
                return Err("This bill is already reserved.".into());
            }
            d.finance.bills.push(b);
        }
        d.finance.transactions.remove(i);
        Ok(())
    })?;
    s.finance_view.plan.undo = None;
    s.notice = "Undone.".into();
    Ok(())
}

pub(super) fn entry(mut c: El, s: &State, t: Theme) -> El {
    let view = &s.finance_view;
    if let Some((_, expense, bill)) = &view.plan.undo {
        c = c.child(
            row()
                .w_full()
                .center_y()
                .gap(8.)
                .child(
                    t.body(format!(
                        "{} · {} · {}",
                        expense.date,
                        expense.description,
                        expense.amount.abs()
                    ))
                    .w(0.)
                    .grow(1.)
                    .wrap_anywhere(),
                )
                .child(t.button(
                    "undo-expense",
                    if bill.is_some() {
                        "Undo payment"
                    } else {
                        "Undo"
                    },
                    undo,
                )),
        );
    }
    let mut form = t
        .card()
        .key("expense-form")
        .child(t.heading("How much did you spend?"))
        .child(
            t.field(&view.amount_input, "expense-amount", "Amount in USD")
                .placeholder("$0.00", t.quiet)
                .on_edit(|s: &mut State| &mut s.finance_view.amount_input)
                .on_submit(|s: &mut State, tx| {
                    if let Err(e) = record(s, tx, None) {
                        s.notice = e;
                    }
                }),
        );
    if let Some(day) = &view.plan.day {
        form = form.child(
            t.field(day, "expense-date", "Date · YYYY-MM-DD")
                .on_edit(|s: &mut State| s.finance_view.plan.day.as_mut().unwrap()),
        );
    }
    if !view.amount_input.text.is_empty() || !view.category_input.text.is_empty() {
        form = form.child(
            t.field(
                &view.category_input,
                "expense-category",
                "Category (optional)",
            )
            .on_edit(|s: &mut State| &mut s.finance_view.category_input),
        );
    }
    let mut actions = row()
        .w_full()
        .gap(8.)
        .center_y()
        .flex_wrap()
        .child(t.primary("expense-add", "Save expense", |s, tx| record(s, tx, None)));
    if view.plan.day.is_none() {
        actions = actions.child(
            t.action(
                "expense-today",
                format!("Today · {}", s.display(s.now, "%b %-d")),
                |s, tx| {
                    s.finance_view.plan.day = Some(TextEdit::new(s.day()));
                    tx.focus("expense-date", true);
                    Ok(())
                },
            )
            .fill(t.card)
            .help("Change date"),
        );
    }
    c.child(form.child(actions))
}
