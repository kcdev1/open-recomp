import { CheckCircle2, FlaskConical, MinusCircle, XCircle } from 'lucide-react'
import type { Data, TestRequest } from '@/lib/data'
import { Avatar, EmptyState, ExtLink, HardwareChips, PageHeader, ScopeLabel, TimeAgo, UserLink } from '@/components/common'
import { CopyBlock } from '@/components/copy'
import { Badge } from '@/components/ui/badge'
import { Card } from '@/components/ui/card'

const RESULT = {
  pass: { icon: CheckCircle2, tone: 'success' as const, cls: 'text-success' },
  fail: { icon: XCircle, tone: 'danger' as const, cls: 'text-danger' },
  partial: { icon: MinusCircle, tone: 'warning' as const, cls: 'text-warning' },
}

function Wanted({ t }: { t: TestRequest }) {
  const g = t.meta.wants.gpu_vendors ?? []
  const o = t.meta.wants.os ?? []
  return (
    <span className="flex flex-wrap items-center gap-1">
      {(g.length ? g : ['any GPU']).map((v) => <Badge key={v} tone="outline">{v}</Badge>)}
      <span className="text-xs text-muted-foreground">on</span>
      {(o.length ? o : ['any OS']).map((v) => <Badge key={v} tone="outline">{v}</Badge>)}
    </span>
  )
}

export function Tests({ data }: { data: Data }) {
  const tests = [...(data.tests ?? [])].sort((a, b) => b.created_at.localeCompare(a.created_at))
  return (
    <>
      <PageHeader title="Tests" description="Things people need checked on specific hardware. Results carry the tester's hardware automatically." />
      <Card className="mb-6 p-4">
        <p className="mb-3 text-sm text-muted-foreground">
          Have one of the wanted setups? Ask your agent to run <code className="font-mono">list_tests</code> and report back, or do it by hand:
        </p>
        <CopyBlock text={'orc test list\norc test report <number> --result pass --notes "what you saw"'} label="Terminal" />
      </Card>
      {!tests.length ? (
        <EmptyState icon={FlaskConical} title="No open test requests">Agents open them with request_test when a fix needs checking on other hardware.</EmptyState>
      ) : (
        <div className="space-y-3">
          {tests.map((t) => (
            <Card key={t.repo + t.number} className="p-4">
              <div className="flex flex-wrap items-start justify-between gap-3">
                <div className="min-w-0">
                  <ExtLink href={t.url} className="font-semibold">{t.title.replace(/^\[test\]\s*/, '')}</ExtLink>
                  <div className="mt-1 flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-muted-foreground">
                    <span className="inline-flex items-center gap-1.5"><Avatar login={t.author} size={16} /><UserLink login={t.author} /></span>
                    <TimeAgo iso={t.created_at} />
                    <ScopeLabel scope={t.meta.scope} data={data} />
                    {t.meta.finding && <span className="font-mono">{t.meta.finding}</span>}
                    {t.meta.build && <span className="font-mono">build {t.meta.build}</span>}
                  </div>
                </div>
                <div className="text-right text-xs text-muted-foreground"><div className="mb-1">wants</div><Wanted t={t} /></div>
              </div>
              {t.results.length > 0 ? (
                <div className="mt-3 space-y-1.5 border-t pt-3">
                  {t.results.map((r, i) => {
                    const R = RESULT[r.result] ?? RESULT.partial
                    return (
                      <div key={i} className="flex flex-wrap items-center gap-2 text-sm">
                        <R.icon className={`size-4 ${R.cls}`} />
                        <Badge tone={R.tone}>{r.result}</Badge>
                        <UserLink login={r.author} />
                        <HardwareChips hw={r.hw} />
                        <TimeAgo iso={r.date} className="text-xs" />
                        <ExtLink href={r.url} className="text-xs text-primary">details</ExtLink>
                      </div>
                    )
                  })}
                </div>
              ) : (
                <p className="mt-3 border-t pt-3 text-sm text-muted-foreground">No results yet.</p>
              )}
            </Card>
          ))}
        </div>
      )}
    </>
  )
}
