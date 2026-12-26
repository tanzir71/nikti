import { PRODUCT_NAME } from '@/brand';
import type { CatalogueSearchHit, CoverageCard as CoverageCardModel } from '@contracts/index';
import { BarChart3, Download, ExternalLink, WifiOff } from 'lucide-react';

interface CoverageCardProps {
  card: CoverageCardModel;
  onDataset?: (hit: CatalogueSearchHit) => void;
  onFetch?: (hit: CatalogueSearchHit) => void;
  onOpenGroup?: (label: string) => void;
  onChartable?: () => void;
}

export function CoverageCard({ card, onDataset, onFetch, onOpenGroup, onChartable }: CoverageCardProps) {
  const arabic = /[\u0600-\u06ff]/.test(card.topic);
  return <article className="coverage-answer-card" dir="auto">
    <header>
      <div><span className="eyebrow">{arabic ? 'تغطية البيانات السعودية' : 'Saudi data coverage'}</span><h3>{arabic ? `البيانات السعودية عن ${card.topic}` : `Saudi data on ${card.topic}`}</h3></div>
      <strong>{arabic ? `${card.datasetCount} مجموعة بيانات من ${card.publisherCount} جهة` : `${card.datasetCount} datasets · ${card.publisherCount} publishers`}</strong>
    </header>
    <div className="coverage-groups">
      {card.groups.map(group => <section key={group.label}>
        <button type="button" className="coverage-group-heading" onClick={() => onOpenGroup?.(group.label)}>
          <span>{group.label}</span><small>{group.count}</small>
        </button>
        {group.datasets.map(hit => <button type="button" className="coverage-dataset" key={hit.dataset.datasetId} onClick={() => onDataset?.(hit)}>
          <span><strong>{title(hit)}</strong><small>{hit.publisherChain} · {hit.dataset.frequency}</small></span>
          <LevelBadge hit={hit} arabic={arabic} />
        </button>)}
        {group.more > 0 && <button type="button" className="coverage-more" onClick={() => onOpenGroup?.(group.label)}>+ {group.more} {arabic ? 'أخرى' : 'more'}</button>}
      </section>)}
    </div>
    {card.unreachableHosts.length > 0 && <div className="coverage-host-warning"><WifiOff /><span>{arabic ? `${card.unreachableHosts.map(host => host.host).join('، ')} غير متاح من هذه الشبكة.` : `${card.unreachableHosts.map(host => host.host).join(', ')} ${card.unreachableHosts.length === 1 ? 'is' : 'are'} not reachable from this network.`}</span></div>}
    <footer>
      {card.groups[0]?.datasets[0] && <button type="button" className="primary-button" onClick={() => onFetch?.(card.groups[0].datasets[0])}><Download /> {arabic ? 'جلب أفضل مجموعة' : 'Fetch top dataset'}</button>}
      <button type="button" className="quiet-button" onClick={onChartable}><BarChart3 /> {arabic ? 'عرض ما يمكن رسمه الآن' : `Show what ${PRODUCT_NAME} can chart now`}</button>
      <button type="button" className="quiet-button" onClick={() => onOpenGroup?.('')}><ExternalLink /> {arabic ? 'استكشاف الكل' : 'Explore all'}</button>
    </footer>
  </article>;
}

function title(hit: CatalogueSearchHit) {
  return hit.dataset.titleEn ?? hit.dataset.titleAr ?? hit.dataset.nativeId;
}

function LevelBadge({ hit, arabic }: { hit: CatalogueSearchHit; arabic: boolean }) {
  const labels = arabic ? { l1: 'متاحة', l2: 'محمَّلة', l3: 'مُعرَّفة', l0: 'مسجلة' } as const : { l1: 'Available', l2: 'Downloaded', l3: 'Mapped', l0: 'Registered' } as const;
  const label = hit.dataset.access === 'import_only' ? arabic ? 'استيراد فقط' : 'Import only' : labels[hit.dataset.level];
  return <span className={`coverage-level ${hit.dataset.level}`}>{label}</span>;
}
