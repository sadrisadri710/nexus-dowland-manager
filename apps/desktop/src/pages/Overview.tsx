import { Activity, CheckCircle2, Database, Gauge } from "lucide-react";
import type { ComponentType } from "react";
import { Area, AreaChart, CartesianGrid, ResponsiveContainer, Tooltip, XAxis, YAxis } from "recharts";
import type { Download, Stats } from "../lib/types";
import { bytes, dateTime, speed } from "../lib/format";
import { PageHeader } from "../components/ui";
import { StatusBadge } from "../components/StatusBadge";

function StatCard({ icon: Icon, label, value, color }: { icon: ComponentType<{ size?: number }>; label: string; value: string; color: string }) {
  return (
    <div className="card p-5 fade-in">
      <div className="flex items-center justify-between">
        <span className="text-[12px] font-semibold muted">{label}</span>
        <span className="rounded-lg p-2" style={{ color, background: `color-mix(in srgb, ${color} 14%, transparent)` }}><Icon size={16} /></span>
      </div>
      <div className="mt-3 text-2xl font-bold tabular-nums tracking-tight">{value}</div>
    </div>
  );
}

const DAYS = ["Paz", "Pzt", "Sal", "Çar", "Per", "Cum", "Cmt"];

export function Overview({ stats, downloads, totalSpeed }: { stats: Stats | null; downloads: Download[]; totalSpeed: number }) {
  const chart = (stats?.dailyBytes ?? []).map(([d, b]) => ({ day: DAYS[new Date(d + "T12:00:00").getDay()], mb: +(b / 1048576).toFixed(2), raw: b }));
  const weekTotal = (stats?.dailyBytes ?? []).reduce((a, [, b]) => a + b, 0);
  const recent = downloads.slice(0, 6);
  return (
    <div>
      <PageHeader title="Genel Bakış" subtitle="İndirme etkinliğinin özeti" />
      <div className="grid grid-cols-2 gap-4 xl:grid-cols-4">
        <StatCard icon={CheckCircle2} label="Tamamlanan dosya" value={(stats?.totalCompleted ?? 0).toLocaleString("tr-TR")} color="var(--color-ok)" />
        <StatCard icon={Database} label="Toplam indirilen veri" value={bytes(stats?.totalBytes ?? 0)} color="var(--color-violet)" />
        <StatCard icon={Activity} label="Aktif indirme" value={String(stats?.active ?? 0)} color="var(--color-accent)" />
        <StatCard icon={Gauge} label="Anlık toplam hız" value={speed(totalSpeed)} color="var(--color-wait)" />
      </div>
      <div className="mt-4 grid gap-4 xl:grid-cols-3">
        <div className="card p-5 xl:col-span-2">
          <div className="mb-4 flex items-baseline justify-between">
            <div className="text-sm font-semibold">Son 7 gün</div>
            <div className="text-[12px] muted">Haftalık toplam: <span className="font-semibold" style={{ color: "var(--text)" }}>{bytes(weekTotal)}</span></div>
          </div>
          <div className="h-56">
            <ResponsiveContainer>
              <AreaChart data={chart} margin={{ left: -10, right: 8, top: 4 }}>
                <defs>
                  <linearGradient id="fill" x1="0" y1="0" x2="0" y2="1">
                    <stop offset="0" stopColor="var(--color-accent)" stopOpacity={0.45} />
                    <stop offset="1" stopColor="#8b5cf6" stopOpacity={0.02} />
                  </linearGradient>
                </defs>
                <CartesianGrid stroke="var(--border)" vertical={false} />
                <XAxis dataKey="day" stroke="var(--muted)" fontSize={11} tickLine={false} axisLine={false} />
                <YAxis stroke="var(--muted)" fontSize={11} tickLine={false} axisLine={false} unit=" MB" />
                <Tooltip
                  contentStyle={{ background: "var(--surface)", border: "1px solid var(--border)", borderRadius: 10, fontSize: 12 }}
                  formatter={(_v, _n, p) => [bytes((p.payload as { raw: number }).raw), "İndirilen"]}
                />
                <Area type="monotone" dataKey="mb" stroke="var(--color-accent)" strokeWidth={2} fill="url(#fill)" />
              </AreaChart>
            </ResponsiveContainer>
          </div>
        </div>
        <div className="card p-5">
          <div className="mb-3 text-sm font-semibold">Son indirmeler</div>
          {recent.length === 0 ? (
            <div className="py-10 text-center text-[12px] muted">Henüz indirme yok.</div>
          ) : (
            <ul className="space-y-3">
              {recent.map((d) => (
                <li key={d.id} className="flex items-center justify-between gap-3">
                  <div className="min-w-0">
                    <div className="truncate text-[13px] font-medium">{d.fileName}</div>
                    <div className="text-[11px] muted">{dateTime(d.createdAt)} · {bytes(d.totalSize)}</div>
                  </div>
                  <StatusBadge status={d.status} />
                </li>
              ))}
            </ul>
          )}
        </div>
      </div>
    </div>
  );
}
