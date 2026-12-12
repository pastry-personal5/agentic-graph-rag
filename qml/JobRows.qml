import QtQuick

/// Rows keyed by ID. Updating them in place keeps focus, selection and scroll
/// position.
ListModel {
    id: root

    function sync(rows: var): void {
        for (let index = 0; index < rows.length; ++index) {
            const json = JSON.stringify(rows[index])
            let found = index
            while (found < count && get(found).rowId !== rows[index].id)
                ++found
            if (found === count)
                insert(index, {rowId: rows[index].id, json: json})
            else {
                if (found !== index)
                    move(found, index, 1)
                if (get(index).json !== json)
                    setProperty(index, "json", json)
            }
        }
        if (count > rows.length)
            remove(rows.length, count - rows.length)
    }
}
