public func renderTable(header: Bool, footer: Bool) -> String {
    if header {
        return "h"
    }
    if footer {
        return "f"
    }
    return ""
}

public func tableRows(bodyRows: () -> sending Int, header: Bool, footer: Bool) -> Int {
    return bodyRows() + (header ? 1 : 0) + (footer ? 1 : 0)
}

public func totalRows(bodyRows: () -> sending Int, headerRows: Int, footerRows: Int) -> Int {
    return bodyRows() + headerRows + footerRows
}
