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

export function ProviderIcon({
  icon,
  providerId,
  alt = "",
  size = 20,
  className = "",
}: ProviderIconProps) {
  const [failed, setFailed] = useState(false);
  const label = (icon?.provider_id || providerId || "G").slice(0, 2).toUpperCase();

  if (failed || !icon) {
    const fallbackSrc = apiUrl("provider-icon/generic.svg");
    if (failed) {
      return (
        <span
          className={`prov-tile bg-[var(--accent-soft)] text-[var(--accent)] text-[10px] font-semibold ${className}`}
          style={{ width: size, height: size }}
          aria-hidden={!alt}
        >
          {label}
        </span>
      );
    }
    return (
      <span
        className={`prov-tile ${className}`}
        style={{ width: size, height: size }}
        data-provider={providerId || "generic"}
      >
        <img
          src={fallbackSrc}
          alt={alt}
          width={size}
          height={size}
          loading="eager"
          decoding="async"
          className="h-full w-full object-contain"
          onError={() => setFailed(true)}
        />
      </span>
    );
  }

  if (icon.paired && icon.dark_file && icon.light_file) {
    return (
      <span
        className={`prov-tile ${className}`}
        style={{ width: size, height: size }}
        data-provider={icon.provider_id}
        data-paired="1"
      >
        <img
          src={apiUrl(icon.dark_file)}
          alt={alt}
          width={size}
          height={size}
          loading="eager"
          decoding="async"
          className="icon-dark h-full w-full object-contain"
          onError={() => setFailed(true)}
        />
        <img
          src={apiUrl(icon.light_file)}
          alt={alt}
          width={size}
          height={size}
          loading="eager"
          decoding="async"
          className="icon-light h-full w-full object-contain"
          onError={() => setFailed(true)}
        />
      </span>
    );
  }

  const singleSrc = icon.file ? apiUrl(icon.file) : apiUrl("provider-icon/generic.svg");
  return (
    <span
      className={`prov-tile ${className}`}
      style={{ width: size, height: size }}
      data-provider={icon.provider_id}
      data-light-bg={icon.light_bg ? "1" : undefined}
      data-dark-light-bg={icon.dark_light_bg ? "1" : undefined}
    >
      <img
        src={singleSrc}
        alt={alt}
        width={size}
        height={size}
        loading="eager"
        decoding="async"
        className="h-full w-full object-contain"
        onError={() => setFailed(true)}
      />
    </span>
  );
}
