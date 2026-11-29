import React from 'react';
import {
  Tag,
  Home,
  ShoppingCart,
  Car,
  HeartPulse,
  GraduationCap,
  Utensils,
  Tv,
  ShoppingBag,
  MoreHorizontal,
  Briefcase,
  Coins,
  Zap,
  TrendingUp,
  Gift,
  Gem,
  Coffee,
  Smartphone,
  Plane,
  Dumbbell,
  Dog,
  Wrench,
  CreditCard,
  Repeat,
  ShieldCheck,
  Music,
  BookOpen,
  Gamepad2,
} from 'lucide-react';

export const CATEGORY_ICON_MAP = {
  Tag,
  Home,
  ShoppingCart,
  Car,
  HeartPulse,
  GraduationCap,
  Utensils,
  Tv,
  ShoppingBag,
  MoreHorizontal,
  Briefcase,
  Coins,
  Zap,
  TrendingUp,
  Gift,
  // Legacy DB value mapped to geometric Gem so existing categories render cleanly
  ['Sparkles']: Gem,
  Gem,
  Coffee,
  Smartphone,
  Plane,
  Dumbbell,
  Dog,
  Wrench,
  CreditCard,
  Repeat,
  ShieldCheck,
  Music,
  BookOpen,
  Gamepad2,
};

export const AVAILABLE_CATEGORY_ICONS = [
  { name: 'Home', label: 'Moradia' },
  { name: 'ShoppingCart', label: 'Mercado' },
  { name: 'Utensils', label: 'Restaurante' },
  { name: 'Coffee', label: 'Café / Padaria' },
  { name: 'Car', label: 'Transporte' },
  { name: 'HeartPulse', label: 'Saúde' },
  { name: 'Dumbbell', label: 'Academia' },
  { name: 'GraduationCap', label: 'Educação' },
  { name: 'BookOpen', label: 'Livros' },
  { name: 'Tv', label: 'Streaming' },
  { name: 'Smartphone', label: 'Celular / App' },
  { name: 'Gamepad2', label: 'Games / Lazer' },
  { name: 'ShoppingBag', label: 'Compras' },
  { name: 'Gift', label: 'Presente / Mimo' },
  { name: 'Gem', label: 'Beleza / Estética' },
  { name: 'Plane', label: 'Viagem' },
  { name: 'Dog', label: 'Pet' },
  { name: 'Wrench', label: 'Manutenção' },
  { name: 'CreditCard', label: 'Cartão' },
  { name: 'Repeat', label: 'Recorrente' },
  { name: 'Briefcase', label: 'Salário / Trabalho' },
  { name: 'Coins', label: 'Adiantamento' },
  { name: 'Zap', label: 'Renda Extra' },
  { name: 'TrendingUp', label: 'Investimentos' },
  { name: 'Tag', label: 'Geral' },
];

export function CategoryIcon({ name = 'Tag', className = 'w-4 h-4' }) {
  const IconComponent = CATEGORY_ICON_MAP[name] || Tag;
  return <IconComponent className={className} />;
}

export function CategoryDot({ color = '#8A867E', className = 'w-2 h-2' }) {
  return (
    <span
      className={`inline-block rounded-[2px] flex-shrink-0 ${className}`}
      style={{ backgroundColor: color || '#8A867E' }}
      aria-hidden="true"
    />
  );
}

export function CategoryMark({ name = 'Tag', color = '#8A867E', size = 'md' }) {
  const boxSize = size === 'sm' ? 'w-7 h-7' : 'w-8 h-8';
  const iconSize = size === 'sm' ? 'w-3.5 h-3.5' : 'w-3.5 h-3.5';
  return (
    <div
      className={`${boxSize} rounded-[4px] bg-subtle border border-line flex items-center justify-center relative overflow-hidden flex-shrink-0`}
    >
      <span
        className="absolute left-0 inset-y-0 w-[2.5px]"
        style={{ backgroundColor: color || '#8A867E' }}
        aria-hidden="true"
      />
      <CategoryIcon name={name} className={`${iconSize} text-ink-secondary`} />
    </div>
  );
}

export default CategoryIcon;
