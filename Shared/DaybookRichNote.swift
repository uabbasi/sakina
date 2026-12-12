import SwiftUI
import SakinaCore

struct DaybookRichNote: View {
    let html: String

    var body: some View {
        var result = AttributedString()
        for span in DaybookNote(html: html).spans {
            var text = AttributedString(span.text)
            var traits: InlinePresentationIntent = []
            if span.style.contains(.bold) { traits.insert(.stronglyEmphasized) }
            if span.style.contains(.italic) { traits.insert(.emphasized) }
            if !traits.isEmpty { text.inlinePresentationIntent = traits }
            if span.style.contains(.underline) { text.underlineStyle = .single }
            if span.style.contains(.strike) { text.strikethroughStyle = .single }
            result.append(text)
        }
        return Text(result)
    }
}
