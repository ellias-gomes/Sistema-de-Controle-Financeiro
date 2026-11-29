let privacyMaskEnabled = false;

export const setGlobalPrivacyMask = (enabled) => {
  privacyMaskEnabled = Boolean(enabled);
};

export const formatCurrency = (val, forceShow = false) => {
  if (privacyMaskEnabled && !forceShow) {
    return 'R$ •••••';
  }
  const number = Number(val) || 0;
  return new Intl.NumberFormat('pt-BR', {
    style: 'currency',
    currency: 'BRL',
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  }).format(number);
};

export const formatDateBR = (dateStr) => {
  if (!dateStr) return '';
  const [year, month, day] = dateStr.split('-');
  return `${day}/${month}/${year}`;
};

export const formatShortDateBR = (dateStr) => {
  if (!dateStr) return '';
  const parts = dateStr.split('-');
  if (parts.length < 3) return dateStr;
  return `${parts[2]}/${parts[1]}`;
};

export const formatMonthLabel = (monthStr) => {
  if (!monthStr) return '';
  const [year, month] = monthStr.split('-');
  const date = new Date(parseInt(year), parseInt(month) - 1, 1);
  return date.toLocaleDateString('pt-BR', { month: 'long', year: 'numeric' });
};

export const formatPercent = (val) => {
  const number = Number(val) || 0;
  return `${number.toFixed(1)}%`;
};
