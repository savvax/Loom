extension Element {
    func showsPage(_ page: Element) -> Bool {
        if pageAttached(page) { return true }
        let shown = pagerShown
        guard shown >= 0 else { return false }
        let pages = layoutChildren
        return shown < pages.count && pages[shown] === page
    }

    public var isOnShownPage: Bool {
        var node = self
        while let parent = node.layoutParent {
            if parent.isPager, !parent.showsPage(node) { return false }
            node = parent
        }
        return true
    }

    var isConcealed: Bool {
        var node: Element? = self
        while let current = node {
            if current.style.hidden { return true }
            node = current.parent
        }
        return isInactiveAlternative
    }
}
