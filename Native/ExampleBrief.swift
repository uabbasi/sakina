import SakinaCore
import SwiftUI

struct ExampleBrief: View {
    let student: Bool
    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            if student {
                Text("Course example").font(.title2.weight(.semibold))
                row("envelope", "A message from your lab partner", "Confirm who will bring the chart to tomorrow’s lab.")
                row("book.pages", "Biology lab", "Two findings still need a caption before the report is due.")
            }
            Text("Elsewhere in your day").font(.headline).padding(.top, 6)
            row("heart", "A steadier week of sleep", "7 h 36 min on average, up 24 minutes from the previous four weeks.")
            row("creditcard", "Spending is $8 below your usual week", "$46 on groceries, $18 on transit and $20 on books.")
        }
    }

    private func row(_ icon: String, _ title: String, _ detail: String) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            Divider()
            Label {
                VStack(alignment: .leading, spacing: 3) {
                    Text(title).font(.headline)
                    Text(detail).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }
            } icon: { Image(systemName: icon).foregroundStyle(.secondary) }
        }
    }
}
