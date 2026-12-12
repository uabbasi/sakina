import SwiftUI

struct PhoneBoards: View {
    @StateObject private var board = TrelloConnection()

    var body: some View {
        List {
            Section { TrelloSetup(trello: board) }
            if board.connected {
                Section("Dated cards") {
                    ForEach(board.cards) { card in
                        VStack(alignment: .leading) {
                            Text(card.title)
                            Text(card.date.formatted(date: .abbreviated, time: card.allDay ? .omitted : .shortened))
                                .font(.caption).foregroundStyle(.secondary)
                        }
                    }
                    if board.cards.isEmpty && !board.busy && !board.refreshFailed {
                        Text("No dated cards in this board.").foregroundStyle(.secondary)
                    }
                }
            }
        }
        .navigationTitle("Trello")
        .task { if board.connected { board.refresh() } }
    }
}
