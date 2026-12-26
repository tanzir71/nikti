import type { HostState } from '@contracts/index';
import { CircleAlert, CircleCheck, CloudOff } from 'lucide-react';

interface HostStateBannerProps {
  host: string;
  state: HostState;
  evidence: string;
  checkedAt?: string | null;
  language?: 'en' | 'ar';
}

const labels: Record<HostState, { en: string; ar: string }> = {
  reachable: { en: 'Reachable', ar: 'متاح' },
  geo_fenced: { en: "This site didn't respond from your network. It may only answer from inside Saudi Arabia.", ar: 'لم يستجب هذا الموقع من شبكتك، وقد لا يتاح إلا من داخل المملكة.' },
  challenge: { en: 'This site blocks automated downloads. Download the file in your browser and drop it here.', ar: 'يمنع هذا الموقع التنزيل الآلي. نزّل الملف من المتصفح ثم أفلته هنا.' },
  waf_403: { en: 'Automated access blocked', ar: 'الوصول الآلي محظور' },
  robots_blocked: { en: 'Automated access not permitted', ar: 'الوصول الآلي غير مسموح' },
  rate_limited: { en: 'Official site is busy', ar: 'الموقع الرسمي مشغول' },
  dns_fail: { en: 'Host could not be resolved', ar: 'تعذر العثور على المضيف' },
  tls_fail: { en: 'Secure connection failed', ar: 'فشل الاتصال الآمن' },
  unknown: { en: 'Not checked yet', ar: 'لم يتم التحقق بعد' },
};

export function HostStateBanner({ host, state, evidence, checkedAt, language = 'en' }: HostStateBannerProps) {
  const Icon = state === 'reachable' ? CircleCheck : state === 'unknown' ? CircleAlert : CloudOff;
  return <article className={`host-state-banner ${state}`} dir={language === 'ar' ? 'rtl' : 'ltr'}>
    <Icon />
    <div><strong>{labels[state][language]}</strong><span>{host}</span><p>{evidence}</p>{checkedAt && <small>{language === 'ar' ? 'آخر تحقق' : 'Checked'} {checkedAt}</small>}</div>
  </article>;
}
