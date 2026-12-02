import * as React from 'react'
import { AlertTriangle, CheckCircle2, ExternalLink, GitMerge, GitPullRequest, Hourglass, ShieldAlert, ShieldCheck, Undo2, Users } from 'lucide-react'
import { cn } from '@/lib/utils'
import { editUrl, hubOf, type Data, type Person, type Pull } from '@/lib/data'
import { Avatar, EmptyState, ExtLink, FindingStatus, PageHeader, ScopeLabel, TimeAgo, UserLink } from '@/components/common'
import { findingHref } from '@/components/finding'
import { Badge } from '@/components/ui/badge'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'

function Section({ icon: Icon, title, count, tone = 'neutral', children, hint }: {
  icon: React.ElementType; title: string; count?: number; tone?: 'neutral' | 'warning' | 'danger' | 'success'; children: React.ReactNode; hint?: React.ReactNode
}) {
  const color = { neutral: 'text-muted-foreground', warning: 'text-warning', danger: 'text-danger', success: 'text-success' }[tone]
  return (
    <Card>
      <CardHeader className="pb-3">
        <CardTitle className="flex items-center gap-2">
          <Icon className={cn('size-4', color)} /> {title}
          {count !== undefined && <Badge tone={count > 0 ? (tone === 'neutral' ? 'outline' : tone) : 'neutral'}>{count}</Badge>}
        </CardTitle>
      </CardHeader>
      <CardContent className="space-y-1">
        {hint && <p className="mb-2 text-xs text-muted-foreground">{hint}</p>}
        {children}
      </CardContent>
    </Card>
  )
}

function Row({ children, className }: { children: React.ReactNode; className?: string }) {
  return <div className={cn('flex flex-wrap items-center justify-between gap-2 rounded-md px-2 py-2 text-sm hover:bg-accent/50', className)}>{children}</div>
}

function TrustBadge({ p }: { p?: Person }) {
  if (!p) return <Badge tone="warning">new</Badge>
  if (p.quarantined) return <Badge tone="danger">quarantined</Badge>
  if (p.coordinator) return <Badge tone="primary">coordinator</Badge>
  return p.trusted ? <Badge tone="success">trusted &middot; {p.score}</Badge> : <Badge tone="warning">new &middot; {p.score}</Badge>
}

function PullRow({ pr, person, merged }: { pr: Pull; person?: Person; merged?: boolean }) {
  return (
    <Row>
      <span className="flex min-w-0 items-center gap-2">
        <Avatar login={pr.author} size={20} />
        <ExtLink href={pr.url} className="truncate font-medium">{pr.title}</ExtLink>
        <Badge>{pr.kind}</Badge>
      </span>
      <span className="flex items-center gap-2 text-xs text-muted-foreground">
        <UserLink login={pr.author} /> <TrustBadge p={person} />
        {merged ? <>merged <TimeAgo iso={pr.merged_at ?? pr.created_at} /></> : <TimeAgo iso={pr.created_at} />}
        <ExtLink href={pr.url} className="inline-flex items-center gap-1 text-primary">
          {merged ? <><Undo2 className="size-3.5" /> open to revert</> : <>review <ExternalLink className="size-3" /></>}
        </ExtLink>
      </span>
    </Row>
  )
}

export function Review({ data }: { data: Data }) {
  const hub = hubOf(data)
  const people = new Map((data.people ?? []).map((p) => [`${p.repo}|${p.login.toLowerCase()}`, p]))
  const personOf = (repo: string, login: string) => people.get(`${repo}|${login.toLowerCase()}`)
  const pulls = data.pulls ?? []
  const needsHuman = pulls.filter((p) => p.labels.includes('orc:needs-human'))
  const otherOpen = pulls.filter((p) => !p.labels.includes('orc:needs-human') && p.kind !== 'other')
  const requests = data.requests ?? []
  const disputed = data.findings.filter((f) => f.status === 'disputed')
  const suspect = data.findings.filter((f) => f.suspect && f.status !== 'retracted')
  const expired = data.attempts.filter((a) => a.state === 'expired')
  const mods = data.moderation ?? []
  const maxActive = Math.min(...mods.map((m) => m.max_active_attempts), 5)
  const perUser = new Map<string, number>()
  for (const a of data.attempts.filter((a) => a.state !== 'expired')) perUser.set(`${a.repo}|${a.author}`, (perUser.get(`${a.repo}|${a.author}`) ?? 0) + 1)
  const overLimit = [...perUser.entries()].filter(([, n]) => n >= maxActive)
  const quarantined = mods.flatMap((m) => m.quarantined_users.map((u) => ({ repo: m.repo, u })))
  const total = needsHuman.length + requests.length + disputed.length + overLimit.length

  return (
    <>
      <PageHeader
        title="Review"
        description="Everything waiting for a maintainer. Anyone can look; coordinators act on GitHub through the links."
      >
        <Badge tone={total ? 'warning' : 'success'} className="px-3 py-1 text-sm">{total ? `${total} waiting` : 'All clear'}</Badge>
      </PageHeader>

      <div className="grid gap-5 lg:grid-cols-2">
        <Section icon={GitPullRequest} title="Needs a maintainer" count={needsHuman.length} tone="warning"
          hint="Knowledge changes the validator wouldn't merge on its own: new contributors, promotions to verified, deletions, flagged text.">
          {needsHuman.length ? needsHuman.map((p) => <PullRow key={p.repo + p.number} pr={p} person={personOf(p.repo, p.author)} />) : <p className="text-sm text-muted-foreground">Nothing waiting.</p>}
        </Section>

        <Section icon={Hourglass} title="Game requests" count={requests.length} tone="warning"
          hint={<>Approve by adding the <code className="font-mono">approved</code> label on the issue; the entry is written automatically.</>}>
          {requests.length ? requests.slice(0, 8).map((r) => (
            <Row key={r.repo + r.number}>
              <ExtLink href={r.url} className="truncate font-medium">{r.game?.title || r.game?.name || r.name || r.title}</ExtLink>
              <span className="flex items-center gap-2 text-xs text-muted-foreground">
                <UserLink login={r.author} /> {r.errors.length ? <Badge tone="danger">incomplete</Badge> : <Badge tone="success">valid</Badge>} <TimeAgo iso={r.created_at} />
              </span>
            </Row>
          )) : <p className="text-sm text-muted-foreground">No submissions waiting.</p>}
          {requests.length > 8 && <a href="#/unfiltered" className="block px-2 pt-1 text-xs text-primary">All {requests.length} on Unfiltered</a>}
        </Section>

        <Section icon={ShieldAlert} title="Disputed findings" count={disputed.length} tone="danger"
          hint="Someone brought evidence against these. Keep (resolve the dispute) or retract.">
          {disputed.length ? disputed.map((f) => (
            <Row key={f.repo + f.id}>
              <a href={findingHref(f)} className="truncate font-medium hover:underline">{f.subject}</a>
              <span className="flex items-center gap-2 text-xs text-muted-foreground"><ScopeLabel scope={f.scope} data={data} /> {f.disputes.length} dispute(s)</span>
            </Row>
          )) : <p className="text-sm text-muted-foreground">None.</p>}
        </Section>

        <Section icon={AlertTriangle} title="Suspect findings" count={suspect.length}
          hint="These build on a disputed, retracted or quarantined finding and may need rechecking.">
          {suspect.length ? suspect.map((f) => (
            <Row key={f.repo + f.id}>
              <a href={findingHref(f)} className="truncate font-medium hover:underline">{f.subject}</a>
              <FindingStatus status={f.status} />
            </Row>
          )) : <p className="text-sm text-muted-foreground">None.</p>}
        </Section>

        <Section icon={Users} title="Attempt limits" count={overLimit.length} tone={overLimit.length ? 'warning' : 'neutral'}
          hint={`People at or above ${maxActive} open attempts can't open more until they close or pause some.`}>
          {overLimit.length ? overLimit.map(([k, n]) => {
            const login = k.split('|')[1]
            return (
              <Row key={k}><span className="flex items-center gap-2"><Avatar login={login} size={20} /><UserLink login={login} /></span><Badge tone="warning">{n} open</Badge></Row>
            )
          }) : <p className="text-sm text-muted-foreground">Nobody is at the limit.</p>}
        </Section>

        <Section icon={Hourglass} title="Expired attempts" count={expired.length}
          hint="Leases ran out; they close automatically after the grace period unless renewed.">
          {expired.length ? expired.map((a) => (
            <Row key={a.repo + a.number}>
              <ExtLink href={a.url} className="truncate font-medium">{a.title.replace(/^\[attempt\]\s*/, '')}</ExtLink>
              <span className="text-xs text-muted-foreground"><UserLink login={a.author} /></span>
            </Row>
          )) : <p className="text-sm text-muted-foreground">None.</p>}
        </Section>

        <Section icon={GitMerge} title="Recently merged" count={(data.merged ?? []).length}
          hint="Knowledge changes merged lately. Maintainers roll one back with GitHub's Revert button on the PR, which opens a new PR to merge. Others can't: a PR that deletes or rewrites someone's finding always waits for a maintainer.">
          {(data.merged ?? []).length ? (data.merged ?? []).map((p) => <PullRow key={p.repo + p.number} pr={p} person={personOf(p.repo, p.author)} merged />) : <p className="text-sm text-muted-foreground">Nothing yet.</p>}
          {otherOpen.length > 0 && <p className="px-2 pt-2 text-xs text-muted-foreground">{otherOpen.length} more open knowledge PR(s) are being checked automatically.</p>}
        </Section>

        <Section icon={ShieldCheck} title="Moderation" count={quarantined.length}
          hint={<>Quarantine a person or a finding by editing <ExtLink href={editUrl(hub, 'kb/moderation.toml')} className="font-mono text-primary">kb/moderation.toml</ExtLink>; their content disappears from search, context and this site, and can be restored by removing the line.</>}>
          {quarantined.length ? quarantined.map(({ repo, u }) => (
            <Row key={repo + u}><UserLink login={u} /><Badge tone="danger">quarantined</Badge></Row>
          )) : <p className="text-sm text-muted-foreground">Nobody is quarantined.</p>}
        </Section>
      </div>

      <Card className="mt-5">
        <CardHeader className="pb-3"><CardTitle className="flex items-center gap-2"><CheckCircle2 className="size-4 text-success" /> Contributors</CardTitle></CardHeader>
        <CardContent>
          {(data.people ?? []).length ? (
            <div className="overflow-x-auto">
              <table className="w-full text-sm">
                <thead>
                  <tr className="border-b text-left text-xs text-muted-foreground">
                    {['Person', 'Reputation', 'Findings', 'Verified', 'Reviews given', 'Disputed', 'Retracted', 'Status'].map((h) => <th key={h} className="px-2 py-2 font-medium">{h}</th>)}
                  </tr>
                </thead>
                <tbody>
                  {[...(data.people ?? [])].sort((a, b) => b.score - a.score).map((p) => (
                    <tr key={p.repo + p.login} className="border-b last:border-0">
                      <td className="px-2 py-2"><span className="flex items-center gap-2"><Avatar login={p.login} size={20} /><UserLink login={p.login} /></span></td>
                      <td className="px-2 py-2 tabular-nums font-semibold">{p.score}</td>
                      <td className="px-2 py-2 tabular-nums">{p.findings}</td>
                      <td className="px-2 py-2 tabular-nums">{p.verified}</td>
                      <td className="px-2 py-2 tabular-nums">{p.reviews_given}</td>
                      <td className="px-2 py-2 tabular-nums">{p.disputed}</td>
                      <td className="px-2 py-2 tabular-nums">{p.retracted}</td>
                      <td className="px-2 py-2"><TrustBadge p={p} /></td>
                    </tr>
                  ))}
                </tbody>
              </table>
              {mods[0] && (
                <p className="mt-3 text-xs text-muted-foreground">
                  Changes from people with fewer than {mods[0].trust.auto_merge_after} contributions or reputation below {mods[0].trust.min_reputation} wait for a maintainer.
                  Reputation: +3 per verified finding, +1 per reproduced one, +1 per review given, -2 per disputed, -3 per retracted.
                </p>
              )}
            </div>
          ) : <EmptyState title="No contributors yet" />}
        </CardContent>
      </Card>
    </>
  )
}
