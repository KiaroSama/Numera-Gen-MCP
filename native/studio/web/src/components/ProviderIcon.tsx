"use client";

import { useState } from "react";
import { apiUrl } from "@/lib/api";
import type { IconMeta } from "@/lib/types";

interface ProviderIconProps {
  icon?: IconMeta;
  providerId?: string;
  alt?: string;
  size?: number;
  className?: string;
}

interface ProviderAssetProps {
  src: string;
  label: string;
  alt: string;
  size: number;
  themeClass?: string;
}

// Each rendered asset owns its load state. A new src remounts this component;
// one failed theme variant must never replace the other variant.
function ProviderAsset({ src, label, alt, size, themeClass = "" }: ProviderAssetProps) {
  const [failed, setFailed] = useState(false);

  if (failed) {
    return (
      <span
        className={`${themeClass} flex h-full w-full items-center justify-center bg-[var(--accent-soft)] text-[var(--accent)] text-[10px] font-semibold`}
        role={alt ? "img" : undefined}
        aria-label={alt || undefined}
        aria-hidden={!alt}
      >
        {label}
      </span>
    );
  }

  return (
    <img
      src={src}
      alt={alt}
      width={size}
      height={size}
      loading="eager"
      decoding="async"
      className={`${themeClass} h-full w-full object-contain`}
      onError={() => setFailed(true)}
    />
  );
}

export function ProviderIcon({
  icon,
  providerId,
  alt = "",
  size = 20,
  className = "",
}: ProviderIconProps) {
  const label = (icon?.provider_id || providerId || "G").slice(0, 2).toUpperCase();

  if (icon?.paired && icon.dark_file && icon.light_file) {
    const darkSrc = apiUrl(icon.dark_file);
    const lightSrc = apiUrl(icon.light_file);
    return (
      <span
        className={`prov-tile ${className}`}
        style={{ width: size, height: size }}
        data-provider={icon.provider_id}
        data-paired="1"
      >
        <ProviderAsset
          key={`dark:${darkSrc}`}
          src={darkSrc}
          label={label}
          alt={alt}
          size={size}
          themeClass="icon-dark"
        />
        <ProviderAsset
          key={`light:${lightSrc}`}
          src={lightSrc}
          label={label}
          alt={alt}
          size={size}
          themeClass="icon-light"
        />
      </span>
    );
  }

  const singleSrc = apiUrl(icon?.file || "provider-icon/generic.svg");
  return (
    <span
      className={`prov-tile ${className}`}
      style={{ width: size, height: size }}
      data-provider={icon?.provider_id || providerId || "generic"}
      data-light-bg={icon?.light_bg ? "1" : undefined}
      data-dark-light-bg={icon?.dark_light_bg ? "1" : undefined}
    >
      <ProviderAsset key={singleSrc} src={singleSrc} label={label} alt={alt} size={size} />
    </span>
  );
}
