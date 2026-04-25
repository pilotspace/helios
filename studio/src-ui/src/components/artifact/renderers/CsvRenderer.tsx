/**
 * CsvRenderer -- TanStack Table + Recharts CSV renderer with Table/Chart toggle.
 *
 * Layout:
 *  - Top: Table/Chart segmented control toggle
 *  - Content: Table view (default) or Chart view
 *
 * Table view:
 *  - TanStack Table with sortable columns, sticky headers, alternating rows
 *  - Row height 32px, Geist Mono 13px cells, Geist Sans 12px headers
 *
 * Chart view:
 *  - Recharts LineChart for time-series, BarChart for categorical
 *  - Auto-detect chart type from first column values
 *  - Colors: --accent (#E8833A) primary, --success (#5FB580) secondary
 *
 * Content size limit: 500KB (ART-19)
 * Default export for React.lazy
 */

import { useMemo, useState } from "react";
import {
  useReactTable,
  getCoreRowModel,
  getSortedRowModel,
  flexRender,
  createColumnHelper,
  type SortingState,
} from "@tanstack/react-table";
import {
  LineChart,
  Line,
  BarChart,
  Bar,
  XAxis,
  YAxis,
  CartesianGrid,
  Tooltip,
  ResponsiveContainer,
} from "recharts";
import { AlertTriangle, ArrowUpDown, Table2, TrendingUp } from "lucide-react";

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/** Maximum content size in bytes (500 KB). */
const MAX_CONTENT_SIZE = 500 * 1024;

/** Accent color for primary chart series. */
const ACCENT_COLOR = "#E8833A";

/** Success color for secondary chart series. */
const SUCCESS_COLOR = "#5FB580";

/** Format byte size to human-readable string. */
function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

// ---------------------------------------------------------------------------
// CSV Parser
// ---------------------------------------------------------------------------

/**
 * Parse CSV string into header array + row array of string arrays.
 * Handles quoted fields with commas and embedded newlines.
 */
function parseCsv(raw: string): { headers: string[]; rows: string[][] } {
  const result: string[][] = [];
  let current = "";
  let inQuotes = false;
  let row: string[] = [];

  for (let i = 0; i < raw.length; i++) {
    const ch = raw[i]!;
    const next = raw[i + 1];

    if (inQuotes) {
      if (ch === '"' && next === '"') {
        // Escaped double quote
        current += '"';
        i++;
      } else if (ch === '"') {
        inQuotes = false;
      } else {
        current += ch;
      }
    } else {
      if (ch === '"') {
        inQuotes = true;
      } else if (ch === ",") {
        row.push(current.trim());
        current = "";
      } else if (ch === "\n") {
        row.push(current.trim());
        current = "";
        if (row.length > 0 && row.some((c) => c !== "")) {
          result.push(row);
        }
        row = [];
      } else if (ch === "\r") {
        // Skip carriage return (handle \r\n)
        continue;
      } else {
        current += ch;
      }
    }
  }

  // Push last field and row
  if (current || row.length > 0) {
    row.push(current.trim());
    if (row.some((c) => c !== "")) {
      result.push(row);
    }
  }

  if (result.length === 0) {
    return { headers: [], rows: [] };
  }

  const headers = result[0]!;
  const rows = result.slice(1);
  return { headers, rows };
}

// ---------------------------------------------------------------------------
// Date heuristic
// ---------------------------------------------------------------------------

/** Check if a string looks like a date/timestamp. */
function looksLikeDate(value: string): boolean {
  // ISO date, common date formats
  if (/^\d{4}-\d{2}-\d{2}/.test(value)) return true;
  if (/^\d{1,2}\/\d{1,2}\/\d{2,4}/.test(value)) return true;
  // Try Date.parse -- if it produces a valid date and the string isn't just a number
  if (!/^\d+$/.test(value) && !isNaN(Date.parse(value))) return true;
  return false;
}

/**
 * Determine if the first column is time-series data.
 * If > 50% of non-empty first-column values look like dates, treat as time-series.
 */
function isTimeSeries(rows: string[][]): boolean {
  const sample = rows.slice(0, 20);
  if (sample.length === 0) return false;
  const dateCount = sample.filter((r) => r[0] && looksLikeDate(r[0])).length;
  return dateCount / sample.length > 0.5;
}

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

interface CsvRendererProps {
  content: string;
  artifactId: string;
}

type ViewMode = "table" | "chart";

// ---------------------------------------------------------------------------
// Sub-components
// ---------------------------------------------------------------------------

/** Table/Chart segmented toggle control. */
function ViewToggle({
  mode,
  onChange,
}: {
  mode: ViewMode;
  onChange: (m: ViewMode) => void;
}) {
  return (
    <div
      className="inline-flex rounded-md"
      style={{
        height: "28px",
        border: "1px solid var(--border-subtle, #2A2724)",
        overflow: "hidden",
      }}
    >
      <button
        onClick={() => onChange("table")}
        className="flex items-center gap-1.5 px-3 transition-colors"
        style={{
          height: "100%",
          background:
            mode === "table"
              ? "var(--bg-raised, #24211E)"
              : "transparent",
          color:
            mode === "table"
              ? "var(--fg-primary, #F5F1EB)"
              : "var(--fg-secondary, #A8A29A)",
          fontFamily: "'Geist Sans', system-ui, sans-serif",
          fontSize: "13px",
          fontWeight: 450,
          border: "none",
          borderRight: "1px solid var(--border-subtle, #2A2724)",
          cursor: "pointer",
        }}
      >
        <Table2 size={14} />
        Table
      </button>
      <button
        onClick={() => onChange("chart")}
        className="flex items-center gap-1.5 px-3 transition-colors"
        style={{
          height: "100%",
          background:
            mode === "chart"
              ? "var(--bg-raised, #24211E)"
              : "transparent",
          color:
            mode === "chart"
              ? "var(--fg-primary, #F5F1EB)"
              : "var(--fg-secondary, #A8A29A)",
          fontFamily: "'Geist Sans', system-ui, sans-serif",
          fontSize: "13px",
          fontWeight: 450,
          border: "none",
          cursor: "pointer",
        }}
      >
        <TrendingUp size={14} />
        Chart
      </button>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Table view
// ---------------------------------------------------------------------------

function TableView({
  headers,
  rows,
}: {
  headers: string[];
  rows: string[][];
}) {
  const [sorting, setSorting] = useState<SortingState>([]);

  const columnHelper = createColumnHelper<Record<string, string>>();

  const columns = useMemo(
    () =>
      headers.map((header, idx) =>
        columnHelper.accessor(header, {
          id: `col_${idx}`,
          header: () => header,
          cell: (info) => info.getValue() ?? "",
        }),
      ),
    [headers, columnHelper],
  );

  const data = useMemo(
    () =>
      rows.map((row) => {
        const obj: Record<string, string> = {};
        headers.forEach((h, i) => {
          obj[h] = row[i] ?? "";
        });
        return obj;
      }),
    [headers, rows],
  );

  const table = useReactTable({
    data,
    columns,
    state: { sorting },
    onSortingChange: setSorting,
    getCoreRowModel: getCoreRowModel(),
    getSortedRowModel: getSortedRowModel(),
  });

  return (
    <div className="overflow-auto flex-1">
      <table
        className="w-full border-collapse"
        style={{ tableLayout: "auto" }}
      >
        <thead
          className="sticky top-0 z-10"
          style={{ background: "var(--bg-raised, #24211E)" }}
        >
          {table.getHeaderGroups().map((headerGroup) => (
            <tr key={headerGroup.id}>
              {headerGroup.headers.map((header) => (
                <th
                  key={header.id}
                  onClick={header.column.getToggleSortingHandler()}
                  className="text-left px-3 select-none"
                  style={{
                    height: "32px",
                    fontFamily: "'Geist Sans', system-ui, sans-serif",
                    fontSize: "12px",
                    fontWeight: 450,
                    color: "var(--fg-secondary, #A8A29A)",
                    borderBottom:
                      "1px solid var(--border-subtle, #2A2724)",
                    cursor: "pointer",
                    whiteSpace: "nowrap",
                  }}
                >
                  <span className="inline-flex items-center gap-1">
                    {flexRender(
                      header.column.columnDef.header,
                      header.getContext(),
                    )}
                    <ArrowUpDown
                      size={12}
                      style={{
                        opacity:
                          header.column.getIsSorted() ? 1 : 0.3,
                        color: "var(--fg-secondary, #A8A29A)",
                      }}
                    />
                  </span>
                </th>
              ))}
            </tr>
          ))}
        </thead>
        <tbody>
          {table.getRowModel().rows.map((row, rowIdx) => (
            <tr
              key={row.id}
              style={{
                height: "32px",
                background:
                  rowIdx % 2 === 1
                    ? "var(--bg-panel, #1A1816)"
                    : "transparent",
              }}
            >
              {row.getVisibleCells().map((cell) => (
                <td
                  key={cell.id}
                  className="px-3"
                  style={{
                    fontFamily:
                      "'Geist Mono', ui-monospace, SFMono-Regular, 'SF Mono', Consolas, monospace",
                    fontSize: "13px",
                    color: "var(--fg-primary, #F5F1EB)",
                    whiteSpace: "nowrap",
                    overflow: "hidden",
                    textOverflow: "ellipsis",
                    maxWidth: "300px",
                  }}
                >
                  {flexRender(
                    cell.column.columnDef.cell,
                    cell.getContext(),
                  )}
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Chart view
// ---------------------------------------------------------------------------

function ChartView({
  headers,
  rows,
}: {
  headers: string[];
  rows: string[][];
}) {
  const timeSeries = useMemo(() => isTimeSeries(rows), [rows]);

  // Convert rows to chart data
  const chartData = useMemo(() => {
    return rows.map((row) => {
      const obj: Record<string, string | number> = {};
      headers.forEach((h, i) => {
        const val = row[i] ?? "";
        // For non-x-axis columns, try to parse as number
        if (i === 0) {
          obj[h] = val;
        } else {
          const num = parseFloat(val);
          obj[h] = isNaN(num) ? val : num;
        }
      });
      return obj;
    });
  }, [headers, rows]);

  // Data columns (everything except first column which is x-axis)
  const dataColumns = headers.slice(1);
  const colors = [ACCENT_COLOR, SUCCESS_COLOR, "#60A5FA", "#A78BFA", "#F472B6"];

  const axisStyle = {
    fontFamily: "'Geist Sans', system-ui, sans-serif",
    fontSize: 11,
    fill: "var(--fg-secondary, #A8A29A)",
  };

  if (dataColumns.length === 0 || chartData.length === 0) {
    return (
      <div
        className="flex items-center justify-center flex-1"
        style={{
          fontFamily: "'Geist Sans', system-ui, sans-serif",
          fontSize: "13px",
          color: "var(--fg-secondary, #A8A29A)",
        }}
      >
        Not enough data columns for chart view
      </div>
    );
  }

  const xAxisKey = headers[0] ?? "x";

  if (timeSeries) {
    return (
      <div className="flex-1 p-4" style={{ minHeight: "300px" }}>
        <ResponsiveContainer width="100%" height="100%">
          <LineChart data={chartData}>
            <CartesianGrid
              strokeDasharray="3 3"
              stroke="var(--border-subtle, #2A2724)"
            />
            <XAxis
              dataKey={xAxisKey}
              tick={axisStyle}
              stroke="var(--border-subtle, #2A2724)"
            />
            <YAxis
              tick={axisStyle}
              stroke="var(--border-subtle, #2A2724)"
            />
            <Tooltip
              contentStyle={{
                background: "var(--bg-raised, #24211E)",
                border: "1px solid var(--border-subtle, #2A2724)",
                borderRadius: "8px",
                fontFamily: "'Geist Sans', system-ui, sans-serif",
                fontSize: "12px",
                color: "var(--fg-primary, #F5F1EB)",
              }}
            />
            {dataColumns.map((col, i) => (
              <Line
                key={col}
                type="monotone"
                dataKey={col}
                stroke={colors[i % colors.length]}
                strokeWidth={2}
                dot={false}
              />
            ))}
          </LineChart>
        </ResponsiveContainer>
      </div>
    );
  }

  return (
    <div className="flex-1 p-4" style={{ minHeight: "300px" }}>
      <ResponsiveContainer width="100%" height="100%">
        <BarChart data={chartData}>
          <CartesianGrid
            strokeDasharray="3 3"
            stroke="var(--border-subtle, #2A2724)"
          />
          <XAxis
            dataKey={xAxisKey}
            tick={axisStyle}
            stroke="var(--border-subtle, #2A2724)"
          />
          <YAxis
            tick={axisStyle}
            stroke="var(--border-subtle, #2A2724)"
          />
          <Tooltip
            contentStyle={{
              background: "var(--bg-raised, #24211E)",
              border: "1px solid var(--border-subtle, #2A2724)",
              borderRadius: "8px",
              fontFamily: "'Geist Sans', system-ui, sans-serif",
              fontSize: "12px",
              color: "var(--fg-primary, #F5F1EB)",
            }}
          />
          {dataColumns.map((col, i) => (
            <Bar
              key={col}
              dataKey={col}
              fill={colors[i % colors.length]}
              radius={[4, 4, 0, 0]}
            />
          ))}
        </BarChart>
      </ResponsiveContainer>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Main component
// ---------------------------------------------------------------------------

function CsvRenderer({ content, artifactId }: CsvRendererProps) {
  const [viewMode, setViewMode] = useState<ViewMode>("table");

  const contentSize = new TextEncoder().encode(content).length;
  const oversized = contentSize > MAX_CONTENT_SIZE;

  const { headers, rows } = useMemo(() => parseCsv(content), [content]);

  const isEmpty = headers.length === 0 && rows.length === 0;

  return (
    <div
      className="flex flex-col h-full"
      data-artifact-id={artifactId}
      style={{ background: "var(--bg-deep, #0F0E0D)" }}
    >
      {/* Size limit banner */}
      {oversized && (
        <div
          className="flex items-center gap-2 px-4 py-3 border-l-2"
          style={{
            background: "oklch(0.78 0.12 80 / 0.15)",
            borderColor: "var(--warning, #E0B050)",
          }}
        >
          <AlertTriangle size={16} style={{ color: "var(--warning, #E0B050)" }} />
          <span
            style={{
              fontFamily: "'Geist Sans', system-ui, sans-serif",
              fontSize: "13px",
              color: "var(--fg-primary, #F5F1EB)",
            }}
          >
            Content too large to render ({formatSize(contentSize)} / {formatSize(MAX_CONTENT_SIZE)})
          </span>
        </div>
      )}

      {/* Toggle bar */}
      {!oversized && !isEmpty && (
        <div
          className="flex items-center px-4 py-2 border-b"
          style={{ borderColor: "var(--border-subtle, #2A2724)" }}
        >
          <ViewToggle mode={viewMode} onChange={setViewMode} />
        </div>
      )}

      {/* Content */}
      {oversized ? null : isEmpty ? (
        <div
          className="flex items-center justify-center flex-1"
          style={{
            fontFamily: "'Geist Sans', system-ui, sans-serif",
            fontSize: "13px",
            color: "var(--fg-secondary, #A8A29A)",
          }}
        >
          No data to display
        </div>
      ) : viewMode === "table" ? (
        <TableView headers={headers} rows={rows} />
      ) : (
        <ChartView headers={headers} rows={rows} />
      )}
    </div>
  );
}

export default CsvRenderer;
