"""A tiny dependency-free XLSX writer used by the tournament exporter."""
from __future__ import annotations

from datetime import datetime, timezone
from typing import Any, Dict, Iterable, List, Optional, Tuple
import io
import re
import zipfile
from xml.sax.saxutils import escape


def col_letter(index: int) -> str:
    if index < 1:
        raise ValueError("column index must start at 1")
    result = ""
    current = index
    while current:
        current, remainder = divmod(current - 1, 26)
        result = chr(65 + remainder) + result
    return result


def _cell_ref(row: int, col: int) -> str:
    return f"{col_letter(col)}{row}"


def _number(value: Any) -> Optional[str]:
    if isinstance(value, bool):
        return None
    if isinstance(value, (int, float)):
        return repr(value)
    return None


class Sheet:
    def __init__(self, name: str):
        self.name = name[:31]
        self.cells: Dict[Tuple[int, int], Tuple[Any, int]] = {}
        self.merges: List[str] = []
        self.column_widths: Dict[int, float] = {}
        self.row_heights: Dict[int, float] = {}
        self.freeze_panes: Optional[str] = None
        self.landscape = True

    def set(self, row: int, col: int, value: Any, style: int = 0) -> None:
        if value is None or value == "":
            self.blank(row, col, style)
        else:
            self.cells[(row, col)] = (value, style)

    def blank(self, row: int, col: int, style: int = 0) -> None:
        self.cells[(row, col)] = (None, style)

    def merge(self, top: int, left: int, bottom: int, right: int, style: int = 0) -> None:
        if top > bottom:
            top, bottom = bottom, top
        if left > right:
            left, right = right, left
        if top == bottom and left == right:
            if (top, left) not in self.cells:
                self.blank(top, left, style)
            return
        for existing in self.merges:
            match = re.match(r"([A-Z]+)(\d+):([A-Z]+)(\d+)", existing)
            if not match:
                continue
            def to_col(value: str) -> int:
                result = 0
                for char in value:
                    result = result * 26 + (ord(char) - 64)
                return result
            e_left, e_top, e_right, e_bottom = to_col(match.group(1)), int(match.group(2)), to_col(match.group(3)), int(match.group(4))
            if top <= e_bottom and e_top <= bottom and left <= e_right and e_left <= right:
                raise ValueError(f"overlapping merged ranges: {existing} and {_cell_ref(top, left)}:{_cell_ref(bottom, right)}")
        ref = f"{_cell_ref(top, left)}:{_cell_ref(bottom, right)}"
        if ref not in self.merges:
            self.merges.append(ref)
        if (top, left) not in self.cells:
            self.blank(top, left, style)

    def width(self, col: int, value: float) -> None:
        self.column_widths[col] = value

    def height(self, row: int, value: float) -> None:
        self.row_heights[row] = value

    def _cell_xml(self, row: int, col: int, value: Any, style: int) -> str:
        ref = _cell_ref(row, col)
        style_attr = f' s="{style}"' if style else ""
        numeric = _number(value)
        if numeric is not None:
            return f'<c r="{ref}"{style_attr}><v>{numeric}</v></c>'
        if value is None:
            return f'<c r="{ref}"{style_attr}/>'
        text = escape(str(value))
        return f'<c r="{ref}"{style_attr} t="inlineStr"><is><t xml:space="preserve">{text}</t></is></c>'

    def to_xml(self) -> str:
        rows: Dict[int, List[Tuple[int, Any, int]]] = {}
        for (row, col), (value, style) in self.cells.items():
            rows.setdefault(row, []).append((col, value, style))
        max_col = max((col for _, col in self.cells), default=1)
        max_row = max((row for row, _ in self.cells), default=1)
        parts: List[str] = [
            '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>',
            '<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" '
            'xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">',
        ]
        if self.freeze_panes:
            parts.append(
                '<sheetViews><sheetView workbookViewId="0">'
                f'<pane ySplit="2" topLeftCell="{self.freeze_panes}" activePane="bottomLeft" state="frozen"/>'
                f'<selection pane="bottomLeft" activeCell="{self.freeze_panes}" sqref="{self.freeze_panes}"/>'
                '</sheetView></sheetViews>'
            )
        else:
            parts.append('<sheetViews><sheetView workbookViewId="0"/></sheetViews>')
        parts.append('<sheetFormatPr defaultRowHeight="20"/>')
        if self.column_widths:
            parts.append('<cols>')
            for col, width in sorted(self.column_widths.items()):
                parts.append(f'<col min="{col}" max="{col}" width="{width}" customWidth="1"/>')
            parts.append('</cols>')
        parts.append('<sheetData>')
        for row_index in sorted(rows):
            attrs = f' r="{row_index}"'
            if row_index in self.row_heights:
                attrs += f' ht="{self.row_heights[row_index]}" customHeight="1"'
            parts.append(f'<row{attrs}>')
            for col, value, style in sorted(rows[row_index], key=lambda item: item[0]):
                parts.append(self._cell_xml(row_index, col, value, style))
            parts.append('</row>')
        parts.append('</sheetData>')
        if self.merges:
            parts.append(f'<mergeCells count="{len(self.merges)}">')
            for merge_ref in self.merges:
                parts.append(f'<mergeCell ref="{merge_ref}"/>')
            parts.append('</mergeCells>')
        parts.append('<pageMargins left="0.35" right="0.35" top="0.5" bottom="0.5" header="0.2" footer="0.2"/>')
        parts.append('<pageSetup paperSize="9" orientation="landscape" fitToWidth="1" fitToHeight="0"/>')
        parts.append('</worksheet>')
        return "".join(parts)


def _styles_xml() -> str:
    fonts = [
        '<font><sz val="11"/><color rgb="FF1B2430"/><name val="Microsoft YaHei"/></font>',
        '<font><b/><sz val="20"/><color rgb="FFFFFFFF"/><name val="Microsoft YaHei"/></font>',
        '<font><b/><sz val="14"/><color rgb="FFFFFFFF"/><name val="Microsoft YaHei"/></font>',
        '<font><b/><sz val="11"/><color rgb="FF1B2430"/><name val="Microsoft YaHei"/></font>',
        '<font><b/><sz val="10"/><color rgb="FF3D4A5C"/><name val="Microsoft YaHei"/></font>',
        '<font><sz val="9"/><color rgb="FF6B7788"/><name val="Microsoft YaHei"/></font>',
        '<font><b/><sz val="12"/><color rgb="FF1B2430"/><name val="Microsoft YaHei"/></font>',
        '<font><b/><sz val="11"/><color rgb="FFFFFFFF"/><name val="Microsoft YaHei"/></font>',
    ]
    fills = [
        '<fill><patternFill patternType="none"/></fill>',
        '<fill><patternFill patternType="gray125"/></fill>',
        '<fill><patternFill patternType="solid"><fgColor rgb="FF15283D"/><bgColor indexed="64"/></patternFill></fill>',
        '<fill><patternFill patternType="solid"><fgColor rgb="FF2F6FED"/><bgColor indexed="64"/></patternFill></fill>',
        '<fill><patternFill patternType="solid"><fgColor rgb="FFC24D75"/><bgColor indexed="64"/></patternFill></fill>',
        '<fill><patternFill patternType="solid"><fgColor rgb="FFDCE9F7"/><bgColor indexed="64"/></patternFill></fill>',
        '<fill><patternFill patternType="solid"><fgColor rgb="FFF2F5F9"/><bgColor indexed="64"/></patternFill></fill>',
        '<fill><patternFill patternType="solid"><fgColor rgb="FF1B998B"/><bgColor indexed="64"/></patternFill></fill>',
        '<fill><patternFill patternType="solid"><fgColor rgb="FFFFF3CD"/><bgColor indexed="64"/></patternFill></fill>',
        '<fill><patternFill patternType="solid"><fgColor rgb="FFFCE8EF"/><bgColor indexed="64"/></patternFill></fill>',
        '<fill><patternFill patternType="solid"><fgColor rgb="FFFFFFFF"/><bgColor indexed="64"/></patternFill></fill>',
    ]
    borders = [
        '<border><left/><right/><top/><bottom/><diagonal/></border>',
        '<border><left style="thin"><color rgb="FFD0D7E2"/></left><right style="thin"><color rgb="FFD0D7E2"/></right><top style="thin"><color rgb="FFD0D7E2"/></top><bottom style="thin"><color rgb="FFD0D7E2"/></bottom><diagonal/></border>',
        '<border><left style="medium"><color rgb="FF8FA4BF"/></left><right style="medium"><color rgb="FF8FA4BF"/></right><top style="medium"><color rgb="FF8FA4BF"/></top><bottom style="medium"><color rgb="FF8FA4BF"/></bottom><diagonal/></border>',
    ]
    xfs = [
        '<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>',
        '<xf numFmtId="0" fontId="1" fillId="2" borderId="2" xfId="0" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1"><alignment horizontal="center" vertical="center" wrapText="1"/></xf>',
        '<xf numFmtId="0" fontId="2" fillId="3" borderId="1" xfId="0" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1"><alignment horizontal="center" vertical="center" wrapText="1"/></xf>',
        '<xf numFmtId="0" fontId="2" fillId="4" borderId="1" xfId="0" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1"><alignment horizontal="center" vertical="center" wrapText="1"/></xf>',
        '<xf numFmtId="0" fontId="3" fillId="5" borderId="1" xfId="0" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1"><alignment horizontal="center" vertical="center" wrapText="1"/></xf>',
        '<xf numFmtId="0" fontId="3" fillId="6" borderId="1" xfId="0" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1"><alignment horizontal="center" vertical="center" wrapText="1"/></xf>',
        '<xf numFmtId="0" fontId="7" fillId="7" borderId="1" xfId="0" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1"><alignment horizontal="center" vertical="center" wrapText="1"/></xf>',
        '<xf numFmtId="0" fontId="3" fillId="8" borderId="1" xfId="0" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1"><alignment horizontal="center" vertical="center" wrapText="1"/></xf>',
        '<xf numFmtId="0" fontId="4" fillId="6" borderId="1" xfId="0" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1"><alignment horizontal="center" vertical="center" wrapText="1"/></xf>',
        '<xf numFmtId="0" fontId="0" fillId="10" borderId="1" xfId="0" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1"><alignment horizontal="center" vertical="center" wrapText="1"/></xf>',
        '<xf numFmtId="0" fontId="0" fillId="10" borderId="1" xfId="0" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1"><alignment horizontal="left" vertical="center" wrapText="1"/></xf>',
        '<xf numFmtId="0" fontId="5" fillId="0" borderId="0" xfId="0" applyFont="1" applyAlignment="1"><alignment horizontal="left" vertical="center" wrapText="1"/></xf>',
        '<xf numFmtId="0" fontId="6" fillId="10" borderId="1" xfId="0" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1"><alignment horizontal="center" vertical="center" wrapText="1"/></xf>',
        '<xf numFmtId="0" fontId="6" fillId="6" borderId="1" xfId="0" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1"><alignment horizontal="left" vertical="center" wrapText="1"/></xf>',
        '<xf numFmtId="0" fontId="3" fillId="9" borderId="1" xfId="0" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1"><alignment horizontal="center" vertical="center" wrapText="1"/></xf>',
        '<xf numFmtId="0" fontId="0" fillId="8" borderId="1" xfId="0" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1"><alignment horizontal="center" vertical="center" wrapText="1"/></xf>',
    ]
    return (
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
        '<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">'
        f'<fonts count="{len(fonts)}">{"".join(fonts)}</fonts>'
        f'<fills count="{len(fills)}">{"".join(fills)}</fills>'
        f'<borders count="{len(borders)}">{"".join(borders)}</borders>'
        '<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>'
        f'<cellXfs count="{len(xfs)}">{"".join(xfs)}</cellXfs>'
        '<cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles>'
        '<dxfs count="0"/><tableStyles count="0" defaultTableStyle="TableStyleMedium2" defaultPivotStyle="PivotStyleLight16"/>'
        '</styleSheet>'
    )


class Workbook:
    def __init__(self):
        self.sheets: List[Sheet] = []

    def add_sheet(self, name: str) -> Sheet:
        sheet = Sheet(name)
        self.sheets.append(sheet)
        return sheet

    def to_bytes(self) -> bytes:
        if not self.sheets:
            raise ValueError("workbook needs at least one sheet")
        buffer = io.BytesIO()
        with zipfile.ZipFile(buffer, "w", compression=zipfile.ZIP_DEFLATED) as archive:
            archive.writestr(
                "[Content_Types].xml",
                '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
                '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
                '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
                '<Default Extension="xml" ContentType="application/xml"/>'
                '<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>'
                '<Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>'
                + "".join(
                    f'<Override PartName="/xl/worksheets/sheet{index + 1}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>'
                    for index in range(len(self.sheets))
                )
                + '<Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>'
                '<Override PartName="/docProps/app.xml" ContentType="application/vnd.openxmlformats-officedocument.extended-properties+xml"/>'
                '</Types>',
            )
            archive.writestr(
                "_rels/.rels",
                '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
                '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
                '<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>'
                '<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/>'
                '<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties" Target="docProps/app.xml"/>'
                '</Relationships>',
            )
            sheets_xml = "".join(
                f'<sheet name="{escape(sheet.name)}" sheetId="{index + 1}" r:id="rId{index + 1}"/>'
                for index, sheet in enumerate(self.sheets)
            )
            archive.writestr(
                "xl/workbook.xml",
                '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
                '<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" '
                'xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">'
                f'<sheets>{sheets_xml}</sheets><calcPr calcId="191029" fullCalcOnLoad="1"/></workbook>',
            )
            workbook_rels = "".join(
                f'<Relationship Id="rId{index + 1}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet{index + 1}.xml"/>'
                for index in range(len(self.sheets))
            )
            workbook_rels += (
                f'<Relationship Id="rId{len(self.sheets) + 1}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>'
            )
            archive.writestr(
                "xl/_rels/workbook.xml.rels",
                '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
                '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
                + workbook_rels
                + '</Relationships>',
            )
            archive.writestr("xl/styles.xml", _styles_xml())
            for index, sheet in enumerate(self.sheets):
                archive.writestr(f"xl/worksheets/sheet{index + 1}.xml", sheet.to_xml())
            now = datetime.now(timezone.utc).replace(microsecond=0).isoformat().replace("+00:00", "Z")
            archive.writestr(
                "docProps/core.xml",
                '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
                '<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" '
                'xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/" '
                'xmlns:dcmitype="http://purl.org/dc/dcmitype/" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">'
                '<dc:creator>赛事抽签与赛程编排器</dc:creator><cp:lastModifiedBy>赛事抽签与赛程编排器</cp:lastModifiedBy>'
                f'<dcterms:created xsi:type="dcterms:W3CDTF">{now}</dcterms:created>'
                f'<dcterms:modified xsi:type="dcterms:W3CDTF">{now}</dcterms:modified>'
                '</cp:coreProperties>',
            )
            archive.writestr(
                "docProps/app.xml",
                '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
                '<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties" '
                'xmlns:vt="http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes">'
                '<Application>赛事抽签与赛程编排器</Application></Properties>',
            )
        return buffer.getvalue()

    def save(self, path: str) -> None:
        with open(path, "wb") as handle:
            handle.write(self.to_bytes())
